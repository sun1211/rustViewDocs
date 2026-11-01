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
  // Iterative depth-first search (no recursion) for the first descendant with this name
  const stack: XNode[] = [n];
  while (stack.length) {
    // Visit the node; if it matches we are done, otherwise queue its children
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
  footnoteNum = 0;
  fnRefs = new Map<string, number>();
  fld: { instr: string; result: boolean; skip: boolean } | null = null;
  constructor(readonly pkg: OpcPackage, readonly part: string, readonly limits: OpenLimits) {}
}

function loadStyles(ctx: Ctx, x: XNode | undefined): void {
  if (!x) return;
  // Document-wide defaults (font, size, spacing) sit at the bottom of the style cascade
  ctx.docRPr = path(x, "docDefaults", "rPrDefault", "rPr");
  ctx.docPPr = path(x, "docDefaults", "pPrDefault", "pPr");
  // Index every style by id; basedOn links are followed later by chain()
  for (const s of kids(x, "style")) {
    const id = attr(s, "styleId");
    if (!id) continue;
    const def: StyleDef = {
      id, name: attr(kid(s, "name"), "val") ?? id, type: attr(s, "type") ?? "paragraph",
      basedOn: attr(kid(s, "basedOn"), "val"), pPr: kid(s, "pPr"), rPr: kid(s, "rPr"), tblPr: kid(s, "tblPr"),
      isDefault: attr(s, "default") === "1",
    };
    ctx.styles.set(id, def);
    // The default paragraph style (usually "Normal") applies to paragraphs without an explicit pStyle
    if (def.isDefault && def.type === "paragraph") ctx.defaultPara = def;
  }
}

function chain(ctx: Ctx, id: string | undefined): StyleDef[] {
  const out: StyleDef[] = [];
  // Cycle guard: a hostile basedOn loop must not hang the reader
  const seen = new Set<string>();
  while (id && !seen.has(id)) {
    seen.add(id);
    const s = ctx.styles.get(id);
    if (!s) break;
    // Root style first so derived styles override their bases when applied in order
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
  // Font: explicit name wins; theme fonts (asciiTheme) map to the Office defaults
  const rf = kid(rPr, "rFonts");
  if (rf) {
    const f = attr(rf, "ascii") ?? attr(rf, "hAnsi") ?? attr(rf, "eastAsia");
    if (f) s.font = f;
    else if (attr(rf, "asciiTheme")) s.font = attr(rf, "asciiTheme")!.startsWith("major") ? "Calibri Light" : "Calibri";
    ctx.fonts.add(s.font);
  }
  // Size is stored in half-points
  const sz = numAttr(kid(rPr, "sz"), "val");
  if (sz !== undefined && sz > 0) s.size = sz / 2;
  // Toggle properties only override when present
  const b = onOff(kid(rPr, "b")); if (b !== undefined) s.bold = b;
  const i = onOff(kid(rPr, "i")); if (i !== undefined) s.italic = i;
  const st = onOff(kid(rPr, "strike")); if (st !== undefined) s.strike = st;
  // Small caps are approximated as all caps
  const caps = onOff(kid(rPr, "caps")) ?? onOff(kid(rPr, "smallCaps")); if (caps !== undefined) s.caps = caps;
  const u = kid(rPr, "u"); if (u) s.underline = attr(u, "val") !== "none";
  // "auto" means no explicit colour (black on a light page)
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
  // Indents are in twips (1/20 pt); "hanging" is stored as a negative first-line indent
  const ind = kid(pPr, "ind");
  if (ind) {
    const l = numAttr(ind, "left") ?? numAttr(ind, "start"), r = numAttr(ind, "right") ?? numAttr(ind, "end");
    if (l !== undefined) p.left = twipToPt(l);
    if (r !== undefined) p.right = twipToPt(r);
    const fl = numAttr(ind, "firstLine"), hg = numAttr(ind, "hanging");
    // hanging and firstLine are mutually exclusive; hanging wins
    if (hg !== undefined) p.firstLine = -twipToPt(hg); else if (fl !== undefined) p.firstLine = twipToPt(fl);
  }
  // Space before/after in twips; line is 240ths of a line ("auto") or an absolute twip height (exact / atLeast)
  const sp = kid(pPr, "spacing");
  if (sp) {
    const b = numAttr(sp, "before"), a = numAttr(sp, "after"), line = numAttr(sp, "line"), rule = attr(sp, "lineRule");
    if (b !== undefined) p.before = twipToPt(b);
    if (a !== undefined) p.after = twipToPt(a);
    if (line !== undefined) {
      p.lineExact = p.lineAtLeast = undefined;
      // exact = fixed line height, atLeast = minimum, anything else = multiple of the natural height
      if (rule === "exact") p.lineExact = twipToPt(line);
      else if (rule === "atLeast") p.lineAtLeast = twipToPt(line);
      else p.lineMul = line / 240;
    }
  }
  const kn = onOff(kid(pPr, "keepNext")); if (kn !== undefined) p.keepNext = kn;
  const pb = onOff(kid(pPr, "pageBreakBefore")); if (pb !== undefined) p.pageBreakBefore = pb;
  const shd = kid(pPr, "shd"); if (shd) p.shade = hex6(attr(shd, "fill")) ?? p.shade;
  // Custom tab stops (twips -> pt); "clear" entries remove inherited stops
  const tabs = kid(pPr, "tabs");
  if (tabs) p.tabs = kids(tabs, "tab").filter((t) => attr(t, "val") !== "clear").map((t) => twipToPt(numAttr(t, "pos") ?? 0)).sort((a, b) => a - b);
}

function loadNumbering(ctx: Ctx, x: XNode | undefined): void {
  if (!x) return;
  // Level definitions: number format, text pattern and indents per list level
  for (const a of kids(x, "abstractNum")) {
    // Abstract definitions are keyed by id; num entries below point at them
    const id = attr(a, "abstractNumId");
    if (!id) continue;
    const lv = new Map<number, { fmt: string; text: string; start: number; left?: number; hanging?: number }>();
    // One entry per list level (0-8)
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
  // A num (numId) points at an abstract definition and may restart numbering via overrides
  for (const n of kids(x, "num")) {
    const id = attr(n, "numId"), abs = attr(kid(n, "abstractNumId"), "val");
    if (!id || !abs) continue;
    // lvlOverride/startOverride restarts a list at a given number
    const overrides = new Map<number, number>();
    for (const o of kids(n, "lvlOverride")) {
      const s = numAttr(kid(o, "startOverride"), "val");
      if (s !== undefined) overrides.set(numAttr(o, "ilvl") ?? 0, s);
    }
    ctx.nums.set(id, { abstractId: abs, overrides });
  }
}

const roman = (n: number, lower: boolean): string => {
  // Greedy Roman numeral conversion from the largest value down
  const t: [number, string][] = [[1000, "M"], [900, "CM"], [500, "D"], [400, "CD"], [100, "C"], [90, "XC"], [50, "L"], [40, "XL"], [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"]];
  let out = "";
  // Subtract the largest numeral value repeatedly
  for (const [v, s] of t) while (n >= v) { out += s; n -= v; }
  return lower ? out.toLowerCase() : out;
};
const letters = (n: number, lower: boolean): string => {
  let s = "";
  // Bijective base-26: 1 -> a, 26 -> z, 27 -> aa
  for (let k = n; k > 0; k = Math.floor((k - 1) / 26)) s = String.fromCharCode(65 + ((k - 1) % 26)) + s;
  return lower ? s.toLowerCase() : s;
};
function formatNum(n: number, fmt: string): string {
  // Map the Word number format name to its text form; unknown formats fall back to decimal
  switch (fmt) {
    case "lowerLetter": return letters(n, true);
    case "upperLetter": return letters(n, false);
    case "lowerRoman": return roman(n, true);
    // Roman numerals and letters are computed; "none" shows no number at all
    case "upperRoman": return roman(n, false);
    case "decimalZero": return String(n).padStart(2, "0");
    case "none": return "";
    default: return String(n);
  }
}

function numberLabel(ctx: Ctx, numId: string, ilvl: number): { label: string; left?: number; hanging?: number } | undefined {
  // numId 0 means "no list" (explicitly removes inherited numbering)
  if (numId === "0") return undefined;
  const num = ctx.nums.get(numId);
  const levels = num && ctx.abstracts.get(num.abstractId);
  const lvl = levels?.get(ilvl);
  if (!num || !levels || !lvl) return undefined;
  if (lvl.fmt === "bullet") {
    const t = lvl.text;
    // Symbol-font bullets live in the private-use area and cannot be drawn without that font: use a standard bullet
    const ch = t === "" || /[-]/.test(t) ? "•" : t === "o" ? "◦" : t === "§" ? "▪" : t;
    return { label: ch, left: lvl.left, hanging: lvl.hanging };
  }
  // Per-list counters, one per level, in document order
  let c = ctx.counters.get(numId);
  if (!c) { c = []; ctx.counters.set(numId, c); }
  // Increment this level (first use starts at the level's start value or an override)
  c[ilvl] = (c[ilvl] ?? (num.overrides.get(ilvl) ?? lvl.start) - 1) + 1;
  // Deeper levels restart after a shallower one advances
  c.length = ilvl + 1;
  // "%1.%2" style patterns: substitute each level's current counter in its own number format
  const label = lvl.text.replace(/%(\d)/g, (_m, d: string) => {
    const li = Number(d) - 1;
    const l = levels.get(li);
    return formatNum(c![li] ?? l?.start ?? 1, l?.fmt ?? "decimal");
  });
  return { label, left: lvl.left, hanging: lvl.hanging };
}

function loadImage(ctx: Ctx, drawing: XNode): Inline | undefined {
  // The picture is referenced by relationship id; its size comes from the drawing extent (EMU)
  const blip = descendant(drawing, "blip");
  const rid = attr(blip, "embed");
  const ext = descendant(drawing, "extent");
  if (!rid || !ext) return undefined;
  // Only internal parts are loaded: external image links are never fetched
  const rel = ctx.pkg.relById(ctx.part, rid);
  const w = emuToPt(numAttr(ext, "cx") ?? 0), h = emuToPt(numAttr(ext, "cy") ?? 0);
  if (!rel || rel.external || w <= 0 || h <= 0) return undefined;
  const mime = mimeForPart(rel.target);
  const bytes = mime ? ctx.pkg.bytes(rel.target) : undefined;
  // Unknown type (EMF/WMF), missing part or oversize image: skip and count it for the warning
  if (!mime || !bytes || bytes.length > MAX_IMAGE_BYTES) { ctx.skippedImages++; return undefined; }
  return { t: "image", w, h, mime, bytes };
}

interface ParaCtx { links: Map<string, string>; }

function runsOf(ctx: Ctx, n: XNode, style: RunStyle, link: string | undefined, out: Inline[], marks: string[]): void {
  for (const c of kids(n)) {
    switch (c.name) {
      // A run: copy the paragraph style, then apply the run style and direct formatting
      case "r": {
        const st: RunStyle = { ...style };
        const rs = attr(path(c, "rPr", "rStyle"), "val");
        if (rs) for (const d of chain(ctx, rs)) applyRPr(ctx, st, d.rPr);
        applyRPr(ctx, st, kid(c, "rPr"));
        for (const k of kids(c)) {
          // Complex fields: begin -> instruction -> separate -> cached result -> end
          if (k.name === "fldChar") {
            const ty = attr(k, "fldCharType");
            // Start collecting the field instruction text
            if (ty === "begin") ctx.fld = { instr: "", result: false, skip: false };
            else if (ty === "separate" && ctx.fld) {
              ctx.fld.result = true;
              const kind = fieldKind(ctx.fld.instr);
              if (kind) { out.push({ t: "field", kind, style: st }); ctx.fld.skip = true; }
            } else if (ty === "end") ctx.fld = null;
            continue;
          }
          // Instruction text (e.g. " PAGE ") is accumulated, never shown
          if (k.name === "instrText") { if (ctx.fld && !ctx.fld.result) ctx.fld.instr += textOf(k); continue; }
          // For PAGE/NUMPAGES the cached result is replaced by the live value at layout time
          if (ctx.fld?.skip) continue;
          // Footnotes are numbered by order of reference, not by their id in the file
          if (k.name === "footnoteReference") {
            const id = attr(k, "id") ?? "";
            if (!ctx.fnRefs.has(id)) ctx.fnRefs.set(id, ++ctx.footnoteNum);
            out.push({ t: "fnref", num: ctx.fnRefs.get(id)!, style: { ...st, vert: "sup" } });
          }
          else if (k.name === "t") out.push({ t: "text", text: textOf(k), style: st, link });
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
      // External link (relationship) or internal link (bookmark anchor)
      case "hyperlink": {
        const rel = ctx.pkg.relById(ctx.part, attr(c, "r:id") ?? attr(c, "id"));
        const target = rel?.external ? rel.target : attr(c, "anchor") ? `#${attr(c, "anchor")}` : undefined;
        runsOf(ctx, c, style, target ?? link, out, marks);
        break;
      }
      // Simple field: PAGE/NUMPAGES become live values, other fields show their cached result
      case "fldSimple": {
        const kind = fieldKind(attr(c, "instr") ?? "");
        if (kind) out.push({ t: "field", kind, style: { ...style, ...(() => { const st = { ...style }; applyRPr(ctx, st, path(c, "r", "rPr")); return st; })() } });
        else runsOf(ctx, c, style, link, out, marks);
        break;
      }
      case "ins": case "smartTag": case "sdt": case "sdtContent": case "customXml":
        runsOf(ctx, c, style, link, out, marks);
        break;
      // Bookmarks are internal link targets; their page is resolved after layout
      case "bookmarkStart": { const nm = attr(c, "name"); if (nm) marks.push(nm); break; }
      default: break; // del, proofErr, commentRangeStart and friends carry no visible content
    }
  }
}

function fieldKind(instr: string): "page" | "pages" | undefined {
  const w = instr.trim().split(/\s+/)[0]?.toUpperCase();
  return w === "PAGE" ? "page" : w === "NUMPAGES" ? "pages" : undefined;
}

function partBlocks(ctx: Ctx, s: XNode, tag: "headerReference" | "footerReference", type: string): Block[] | undefined {
  // Header/footer variant: default, first (title page) or even (not used)
  const ref = kids(s, tag).find((r) => (attr(r, "type") ?? "default") === type);
  const rel = ref ? ctx.pkg.relById(ctx.part, attr(ref, "r:id") ?? attr(ref, "id")) : undefined;
  if (!rel || rel.external) return undefined;
  const x = ctx.pkg.xml(rel.target);
  if (!x) return undefined;
  // Images inside the header resolve against the header part's own relationships.
  // Parse with the header part as the base so its own relationships (images) resolve
  const sub = Object.assign(Object.create(ctx) as Ctx, { part: rel.target });
  const out: Block[] = [];
  parseBlocks(sub, x, out, 0);
  return out;
}

function parseSectPr(s: XNode | undefined, fallback?: SectionProps, ctx?: Ctx): SectionProps {
  const base: SectionProps = fallback ?? { w: 612, h: 792, top: 72, bottom: 72, left: 72, right: 72, continuous: false };
  if (!s) return base;
  // Page size and margins in twips -> points
  const sz = kid(s, "pgSz"), mar = kid(s, "pgMar");
  let w = numAttr(sz, "w") !== undefined ? twipToPt(numAttr(sz, "w")!) : base.w;
  let h = numAttr(sz, "h") !== undefined ? twipToPt(numAttr(sz, "h")!) : base.h;
  // Landscape pages sometimes store width/height unswapped
  if (attr(sz, "orient") === "landscape" && w < h) [w, h] = [h, w];
  const m = (k: string, d: number) => (numAttr(mar, k) !== undefined ? twipToPt(numAttr(mar, k)!) : d);
  const out: SectionProps = { w, h, top: m("top", base.top), bottom: m("bottom", base.bottom), left: m("left", base.left), right: m("right", base.right), continuous: attr(kid(s, "type"), "val") === "continuous" };
  // Guard against margins that leave no content area.
  // Reject impossible geometry (no content area, absurd page size) and fall back to a sane page
  if (out.w - out.left - out.right < 36 || out.h - out.top - out.bottom < 36 || out.w < 72 || out.h < 72 || out.w > 14400 || out.h > 14400) return base;
  const full: SectionProps = { ...out, titlePg: !!kid(s, "titlePg"), headerDist: numAttr(mar, "header") !== undefined ? twipToPt(numAttr(mar, "header")!) : 36, footerDist: numAttr(mar, "footer") !== undefined ? twipToPt(numAttr(mar, "footer")!) : 36 };
  if (ctx) {
    full.header = partBlocks(ctx, s, "headerReference", "default");
    full.footer = partBlocks(ctx, s, "footerReference", "default");
    full.firstHeader = partBlocks(ctx, s, "headerReference", "first");
    full.firstFooter = partBlocks(ctx, s, "footerReference", "first");
  }
  return full;
}

function tableBorders(ctx: Ctx, tblPr: XNode | undefined): boolean {
  // A border counts only if its style is not nil/none
  const has = (b: XNode | undefined) => !!b && kids(b).some((e) => !["nil", "none"].includes(attr(e, "val") ?? "none"));
  let on = false;
  // Table style borders first, direct table borders override them
  const styleId = attr(kid(tblPr, "tblStyle"), "val");
  if (styleId) for (const d of chain(ctx, styleId)) if (d.tblPr && kid(d.tblPr, "tblBorders")) on = has(kid(d.tblPr, "tblBorders"));
  if (kid(tblPr, "tblBorders")) on = has(kid(tblPr, "tblBorders"));
  return on;
}

function parseBlocks(ctx: Ctx, parent: XNode, out: Block[], depth: number): void {
  for (const n of kids(parent)) {
    // Paragraphs and tables are the block-level content; content controls (sdt) are transparent
    if (n.name === "p") out.push(parsePara(ctx, n));
    else if (n.name === "tbl" && depth < 8) out.push(parseTable(ctx, n, depth));
    else if (n.name === "sdt" || n.name === "sdtContent" || n.name === "ins" || n.name === "customXml") parseBlocks(ctx, n, out, depth);
  }
}

function parsePara(ctx: Ctx, p: XNode): Para {
  // Paragraph properties are layered: defaults < style chain < direct formatting
  const pPr = kid(p, "pPr");
  const props = baseParaProps();
  const rs = baseRun();
  // 1. Document defaults
  applyPPr(props, ctx.docPPr);
  applyRPr(ctx, rs, ctx.docRPr);
  const styleId = attr(kid(pPr, "pStyle"), "val") ?? ctx.defaultPara?.id;
  const styleChain = chain(ctx, styleId);
  let numFromStyle: XNode | undefined;
  // 2. The style chain, root first (this also collects numbering defined by a style)
  for (const d of styleChain) { applyPPr(props, d.pPr); applyRPr(ctx, rs, d.rPr); const nm = kid(d.pPr, "numPr"); if (nm) numFromStyle = nm; }
  // 3. Direct paragraph formatting wins
  applyPPr(props, pPr);

  const name = (styleChain[styleChain.length - 1]?.name ?? "").toLowerCase();
  // Headings are recognised by style name ("heading 1"), by Title, or by an outline level
  const hm = /^heading\s*(\d)$/.exec(name);
  const ol = numAttr(path(pPr, "outlineLvl"), "val") ?? numAttr(path(styleChain[styleChain.length - 1]?.pPr, "outlineLvl"), "val");
  if (hm) props.heading = Number(hm[1]);
  else if (name === "title") props.heading = 1;
  else if (ol !== undefined && ol < 9) props.heading = ol + 1;

  // List membership: direct numbering or numbering inherited from the style
  const numPr = kid(pPr, "numPr") ?? numFromStyle;
  if (numPr) {
    const nl = numberLabel(ctx, attr(kid(numPr, "numId"), "val") ?? "0", numAttr(kid(numPr, "ilvl"), "val") ?? 0);
    if (nl) {
      props.label = nl.label;
      // List indents apply only when the paragraph has no indent of its own
      if (nl.left !== undefined && numAttr(path(pPr, "ind"), "left") === undefined) props.left = nl.left;
      if (nl.hanging !== undefined && numAttr(path(pPr, "ind"), "hanging") === undefined) props.firstLine = -nl.hanging;
    }
  }

  const inlines: Inline[] = [];
  const bookmarks: string[] = [];
  // Convert runs, links, fields and drawings into inline items
  runsOf(ctx, p, rs, undefined, inlines, bookmarks);
  const para: Para = { t: "p", props, inlines, bookmarks };
  // A paragraph carrying sectPr ends a section (its page setup applies to everything above)
  const sect = kid(pPr, "sectPr");
  if (sect) para.sectionEnd = parseSectPr(sect, undefined, ctx);
  return para;
}

function parseTable(ctx: Ctx, t: XNode, depth: number): Table {
  const tblPr = kid(t, "tblPr");
  // Column widths in twips -> points
  const grid = kids(kid(t, "tblGrid"), "gridCol").map((g) => twipToPt(numAttr(g, "w") ?? 0));
  // Borders resolved once per table
  const borders = tableBorders(ctx, tblPr);
  const rows = kids(t, "tr").map((tr) => ({
    cells: kids(tr, "tc").map((tc): TableCell => {
      // Cell properties: span, vertical merge, shading, borders
      const pr = kid(tc, "tcPr");
      const vm = kid(pr, "vMerge");
      const blocks: Block[] = [];
      parseBlocks(ctx, tc, blocks, depth + 1);
      // A cell draws borders if its table does or if it declares its own
      const tcb = kid(pr, "tcBorders");
      return {
        span: Math.max(1, numAttr(kid(pr, "gridSpan"), "val") ?? 1),
        vmerge: vm ? (attr(vm, "val") === "restart" ? "restart" : "cont") : undefined,
        shade: hex6(attr(kid(pr, "shd"), "fill")),
        blocks, borders: borders || (!!tcb && kids(tcb).some((e) => !["nil", "none"].includes(attr(e, "val") ?? "none"))),
      };
    }),
  }));
  // Missing grid: derive equal columns from the widest row
  if (grid.length === 0) {
    const n = Math.max(1, ...rows.map((r) => r.cells.reduce((a, c) => a + c.span, 0)));
    for (let i = 0; i < n; i++) grid.push(72);
  }
  return { t: "tbl", grid, rows, borders };
}

export function readDocx(pkg: OpcPackage, limits: OpenLimits): WordModel {
  // Find the main document part from the package relationships
  const declared = pkg.relsOfType("", "officeDocument")[0]?.target;
  // A relationship pointing at a missing part (or outside the package) falls back to the conventional path
  const root = declared && pkg.has(declared) ? declared : "word/document.xml";
  const doc = pkg.xml(root);
  const body = kid(doc, "body");
  // Without a body there is nothing to show
  if (!doc || !body) throw corrupt("missing word/document.xml");
  const ctx = new Ctx(pkg, root, limits);
  const rel = (t: string) => pkg.relsOfType(root, t)[0]?.target;
  // 1. Styles and numbering definitions must be loaded before any paragraph is parsed
  loadStyles(ctx, pkg.xml(rel("styles") ?? "word/styles.xml"));
  loadNumbering(ctx, pkg.xml(rel("numbering") ?? "word/numbering.xml"));

  const blocks: Block[] = [];
  // 2. Parse the body into blocks (paragraphs and tables)
  parseBlocks(ctx, body, blocks, 0);
  const finalSection = parseSectPr(kid(body, "sectPr"), undefined, ctx);
  // A section without its own header/footer inherits the previous section's.
  // 3. A section without its own header/footer inherits the previous section's
  let prev: SectionProps | undefined;
  for (const sec of [...blocks.flatMap((b) => (b.t === "p" && b.sectionEnd ? [b.sectionEnd] : [])), finalSection]) {
    if (prev) {
      sec.header ??= prev.header; sec.footer ??= prev.footer; sec.firstHeader ??= prev.firstHeader; sec.firstFooter ??= prev.firstFooter;
    }
    prev = sec;
  }
  const footnotes = new Map<number, Block[]>();
  // 4. Footnote bodies, keyed by their display number
  const fx = pkg.xml(rel("footnotes") ?? "word/footnotes.xml");
  const sub = Object.assign(Object.create(ctx) as Ctx, { part: rel("footnotes") ?? "word/footnotes.xml" });
  for (const fn of kids(fx, "footnote")) {
    const num = ctx.fnRefs.get(attr(fn, "id") ?? "");
    if (num === undefined) continue;
    const fb: Block[] = [];
    parseBlocks(sub, fn, fb, 0);
    const first = fb.find((b): b is Para => b.t === "p");
    // The footnote's own number is drawn as a superscript label before its text
    if (first) first.inlines.unshift({ t: "text", text: `${num} `, style: { ...baseRun(), size: 9, vert: "sup" } });
    footnotes.set(num, fb);
  }
  if (ctx.skippedImages) ctx.warnings.push(`${ctx.skippedImages} image(s) could not be shown (unsupported or oversized).`);
  const core = pkg.xml("docProps/core.xml");
  return {
    blocks, finalSection, footnotes, warnings: ctx.warnings, fonts: ctx.fonts,
    title: textOf(kid(core, "title")) || undefined, author: textOf(kid(core, "creator")) || undefined,
  };
}
