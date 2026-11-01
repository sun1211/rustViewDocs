// PPTX package → deck model: slide list, layouts/masters, notes, sections, hidden slides, comments, custom shows,
// transitions and the animation timeline (click groups). Engine: $DECKCRAFT pptx::import_checked, model, anim.

import { CorruptDocumentError, type FontFile, type TransitionInfo } from "@viewdocs/core";
import { MAX_EMBEDDED_FONT_BYTES, embeddedSfnt } from "../fonts/embedded.js";
import type { OpcPackage } from "../package/opc.js";
import { attr, kid, kids, numAttr, path, textOf, type XNode } from "../package/xml.js";
import { EMU_PER_PT } from "../color.js";

/** One animation effect on a shape (DeckCraft anim::Effect, reduced). */
export interface Effect {
  readonly shape: number;
  readonly cls: "entr" | "exit" | "emph" | "path";
  readonly preset: number;
  readonly subtype: number;
  readonly durMs: number;
  readonly delayMs: number;
  /** animEffect filter (`circle(in)`, `wheel(4)`, …) naming the shape of shape-style effects. */
  readonly filter?: string;
  /** Effect amount: spin degrees, grow/shrink scale (1.5 = 150 %), transparency (0.5 = 50 %). */
  readonly amount?: number;
  /** Target colour of a colour emphasis (the `p:animClr/p:to` element, resolved against the slide theme). */
  readonly colorTo?: XNode;
  /** Motion path of a path effect (`p:animMotion/@path`, slide fractions relative to the shape). */
  readonly path?: string;
}
/** Effects started by one click (group 0 = effects that start automatically when the slide appears). */
export interface ClickGroup { readonly effects: readonly Effect[]; readonly durationMs: number; readonly auto: boolean }

/** One slide's metadata. */
export interface SlideDef {
  readonly part: string;
  readonly layout?: string | undefined;
  readonly master?: string | undefined;
  readonly hidden: boolean;
  readonly notes?: string | undefined;
  readonly title?: string | undefined;
  section?: string | undefined;
  readonly text: string;
  readonly transition?: TransitionInfo | undefined;
  /** groups[0] is the automatic group (may be empty); groups[1..] are click steps. */
  readonly groups: readonly ClickGroup[];
  readonly comments: readonly { readonly author?: string; readonly text: string }[];
}

/** The whole presentation. */
export interface Deck {
  readonly pkg: OpcPackage;
  readonly size: { readonly w: number; readonly h: number };
  readonly slides: readonly SlideDef[];
  readonly warnings: Map<string, number>;
  readonly title?: string;
  readonly author?: string;
  readonly sections: readonly { readonly name: string; readonly slides: readonly number[] }[];
  readonly fonts: Set<string>;
  readonly customShows: ReadonlyMap<string, readonly number[]>;
  /** Fonts embedded in the presentation (p:embeddedFontLst), loaded for this deck only. */
  readonly embeddedFonts: readonly FontFile[];
}

/** Iterative depth-first search for the first matching descendant. */
export function findDesc(n: XNode | undefined, test: (x: XNode) => boolean): XNode | undefined {
  // Missing subtree: nothing to find
  if (!n) return undefined;
  const stack: XNode[] = [n];
  // Depth-first with an explicit stack (deep hostile XML cannot overflow the call stack)
  while (stack.length) {
    const c = stack.pop()!;
    if (test(c)) return c;
    for (let i = c.children.length - 1; i >= 0; i--) { const k = c.children[i]!; if (typeof k !== "string") stack.push(k); }
  }
  // Nothing matched
  return undefined;
}
/** Every matching descendant in document order (bounded). */
export function allDesc(n: XNode | undefined, test: (x: XNode) => boolean, max = 10_000): XNode[] {
  // Same walk as findDesc, collecting up to max matches
  const out: XNode[] = [];
  if (!n) return out;
  const stack: XNode[] = [n];
  // Children are pushed in reverse so document order is preserved
  while (stack.length && out.length < max) {
    const c = stack.pop()!;
    if (test(c)) out.push(c);
    for (let i = c.children.length - 1; i >= 0; i--) { const k = c.children[i]!; if (typeof k !== "string") stack.push(k); }
  }
  return out;
}

/** Text of a shape's text body. */
export function shapeText(sp: XNode): string {
  return kids(kid(sp, "txBody"), "p").map((p) => textOf(p)).join("\n");
}

/** Placeholder type/index of a shape, picture or frame. */
export function phOf(sp: XNode): { type?: string | undefined; idx?: string | undefined } | undefined {
  const ph = path(sp, "nvSpPr", "nvPr", "ph") ?? path(sp, "nvPicPr", "nvPr", "ph") ?? path(sp, "nvGraphicFramePr", "nvPr", "ph");
  return ph ? { type: attr(ph, "type"), idx: attr(ph, "idx") } : undefined;
}

/** Transition: type from the first child element, duration from spd/dur, advance rules from advClick/advTm. */
function readTransition(t: XNode | undefined): TransitionInfo | undefined {
  if (!t) return undefined;
  const spd = attr(t, "spd");
  // p14 transitions carry an explicit duration in ms; older ones a speed class
  const durMs = numAttr(t, "dur") ?? (spd === "slow" ? 1000 : spd === "med" ? 750 : 500);
  const after = numAttr(t, "advTm");
  const kind = kids(t).find((k) => !["sndAc", "extLst"].includes(k.name));
  // p15 preset transitions name their kind in `prst`; others are the element name
  const type = kind?.name === "prstTrans" ? attr(kind, "prst") ?? "fade" : kind?.name ?? "cut";
  // Variant: orientation + direction, spokes, or "throughBlack"
  const on = (name: string): boolean => attr(kind, name) === "1" || attr(kind, name) === "true";
  // 3-D variants: prism content/inverted (rotate, box, orbit), the p15 presets' invX, fly-through bounce
  const option = [attr(kind, "orient"), attr(kind, "dir"), attr(kind, "spokes"), on("thruBlk") ? "throughBlack" : undefined, on("isContent") ? "content" : undefined, on("isInverted") ? "inverted" : undefined, on("invX") ? "invX" : undefined, on("hasBounce") ? "bounce" : undefined].filter((x): x is string => !!x).join("-");
  return { type, durationMs: Math.min(durMs, 10_000), advanceOnClick: attr(t, "advClick") !== "0", ...(option ? { option } : {}), ...(after !== undefined ? { advanceAfterMs: Math.min(after, 3_600_000) } : {}) };
}

/** Amount of an emphasis: animRot `by` (degrees), animScale `by` (scale factor) or a set opacity (transparency). */
function effectAmount(eff: XNode): number | undefined {
  // Spin: rotation by n 60000ths of a degree
  const rot = numAttr(findDesc(eff, (x) => x.name === "animRot"), "by");
  if (rot !== undefined && Number.isFinite(rot)) return rot / 60000;
  // Grow/Shrink: the x scale of animScale/by in thousandths of a percent
  const by = kid(findDesc(eff, (x) => x.name === "animScale"), "by");
  const sx = numAttr(by, "x");
  if (sx !== undefined && Number.isFinite(sx) && sx > 0) return sx / 100000;
  // Transparency: a set of style.opacity to a value; the amount is 1 − that opacity
  const set = findDesc(eff, (x) => x.name === "set" && textOf(findDesc(x, (y) => y.name === "attrName")).trim() === "style.opacity");
  const val = Number(attr(findDesc(set, (x) => x.name === "strVal"), "val"));
  return set && Number.isFinite(val) ? 1 - Math.min(1, Math.max(0, val)) : undefined;
}

/** Builds click groups from p:timing (main sequence): each top-level par of the main sequence is one group. */
function readTiming(slide: XNode): ClickGroup[] {
  const main = findDesc(kid(slide, "timing"), (x) => x.name === "cTn" && attr(x, "nodeType") === "mainSeq");
  const groups: ClickGroup[] = [{ effects: [], durationMs: 0, auto: true }];
  if (!main) return groups;
  for (const par of kids(kid(main, "childTnLst"), "par")) {
    const top = kid(par, "cTn");
    // A group starts on click when its start condition has delay="indefinite"
    const cond = kid(kid(top, "stCondLst"), "cond");
    const onClick = attr(cond, "delay") === "indefinite";
    const effects: Effect[] = [];
    for (const mid of kids(kid(top, "childTnLst"), "par")) {
      // Each middle par is a time offset inside the group (with/after effects)
      const midCtn = kid(mid, "cTn");
      const offset = Number(attr(kid(kid(midCtn, "stCondLst"), "cond"), "delay") ?? 0) || 0;
      for (const eff of allDesc(midCtn, (x) => x.name === "cTn" && attr(x, "presetClass") !== undefined, 64)) {
        const spid = Number(attr(findDesc(eff, (x) => x.name === "spTgt"), "spid") ?? NaN);
        if (!Number.isFinite(spid)) continue;
        // Duration: the longest behaviour duration inside the effect (indefinite values are ignored)
        const durs = allDesc(eff, (x) => x.name === "cTn" && /^\d+$/.test(attr(x, "dur") ?? ""), 64).map((x) => Number(attr(x, "dur")));
        const own = Number(attr(kid(kid(eff, "stCondLst"), "cond"), "delay") ?? 0) || 0;
        const cls = attr(eff, "presetClass");
        // Shape filter and amount (spin angle in 60000ths of a degree, scale in 1/1000 %, opacity as text)
        const filter = attr(findDesc(eff, (x) => x.name === "animEffect"), "filter");
        const amount = effectAmount(eff);
        // Colour emphases name their target colour; motion paths carry their own path text
        const colorTo = kid(findDesc(eff, (x) => x.name === "animClr"), "to");
        const motion = attr(findDesc(eff, (x) => x.name === "animMotion"), "path");
        effects.push({
          shape: spid, cls: cls === "exit" ? "exit" : cls === "emph" ? "emph" : cls === "path" ? "path" : "entr", preset: numAttr(eff, "presetID") ?? 1, subtype: numAttr(eff, "presetSubtype") ?? 0,
          durMs: Math.min(Math.max(...durs, 1), 60_000), delayMs: Math.min(offset + own, 60_000), ...(filter ? { filter } : {}), ...(amount !== undefined ? { amount } : {}),
          ...(colorTo ? { colorTo } : {}), ...(motion ? { path: motion.slice(0, 1_000_000) } : {}),
        });
      }
    }
    const durationMs = effects.reduce((a, e) => Math.max(a, e.delayMs + e.durMs), 0);
    // Effects that start without a click belong to the automatic group (or extend the previous click group)
    if (!onClick) { const g = groups[groups.length - 1]!; groups[groups.length - 1] = { effects: [...g.effects, ...effects.map((e) => ({ ...e, delayMs: e.delayMs + g.durationMs }))], durationMs: g.durationMs + durationMs, auto: g.auto }; }
    else groups.push({ effects, durationMs, auto: false });
  }
  return groups;
}

/** Comments of a slide (legacy p:cmLst and modern p188 comments share local names). */
function readComments(pkg: OpcPackage, slidePart: string, authors: ReadonlyMap<string, string>): { author?: string; text: string }[] {
  // Comment parts linked from the slide (internal targets only), at most 1000 comments each
  const out: { author?: string; text: string }[] = [];
  for (const rel of pkg.rels(slidePart).filter((r) => r.type === "comments" && !r.external)) {
    for (const cm of allDesc(pkg.xml(rel.target), (x) => x.name === "cm", 1000)) {
      // Author names come from the presentation's commentAuthors part
      const author = authors.get(attr(cm, "authorId") ?? "");
      const text = textOf(kid(cm, "text") ?? kid(cm, "txBody")).trim();
      if (text) out.push({ ...(author ? { author } : {}), text });
    }
  }
  return out;
}

/** Reads the deck model from a .pptx package. */
export function readPptx(pkg: OpcPackage): Deck {
  // 1. Presentation part (a bad relationship falls back to the conventional path)
  const declared = pkg.relsOfType("", "officeDocument")[0]?.target;
  const rootRel = declared && pkg.has(declared) ? declared : "ppt/presentation.xml";
  const pres = pkg.xml(rootRel);
  if (!pres) throw new CorruptDocumentError("missing ppt/presentation.xml");
  // Slide size in EMU → points; impossible sizes are refused
  const sz = kid(pres, "sldSz");
  const size = { w: (numAttr(sz, "cx") ?? 9144000) / EMU_PER_PT, h: (numAttr(sz, "cy") ?? 6858000) / EMU_PER_PT };
  if (size.w < 10 || size.h < 10 || size.w > 14400 || size.h > 14400) throw new CorruptDocumentError("invalid slide size");
  const rels = pkg.rels(rootRel);
  const warnings = new Map<string, number>();
  // Comment authors (legacy commentAuthors.xml and modern authors.xml)
  const authors = new Map<string, string>();
  for (const r of rels.filter((x) => (x.type === "commentAuthors" || x.type === "authors") && !x.external)) for (const a of allDesc(pkg.xml(r.target), (x) => x.name === "cmAuthor" || x.name === "author", 1000)) authors.set(attr(a, "id") ?? "", attr(a, "name") ?? "");
  // 2. Slides in sldIdLst order
  const ids: string[] = [], rids: string[] = [];
  const slides: SlideDef[] = [];
  for (const s of kids(kid(pres, "sldIdLst"), "sldId")) {
    const rel = rels.find((r) => r.id === (attr(s, "r:id") ?? ""));
    // A dangling slide reference is skipped with a warning instead of failing the deck
    if (!rel || rel.external || !pkg.has(rel.target)) { warnings.set("part-missing", (warnings.get("part-missing") ?? 0) + 1); continue; }
    const sx = pkg.xml(rel.target);
    if (!sx) continue;
    ids.push(attr(s, "id") ?? ""); rids.push(rel.id);
    const srel = pkg.rels(rel.target);
    // Slide → layout → master supplies inherited geometry and styles
    const layout = srel.find((r) => r.type === "slideLayout")?.target;
    const master = layout ? pkg.rels(layout).find((r) => r.type === "slideMaster")?.target : undefined;
    // Speaker notes: the body placeholder of the notes slide
    const notesPart = srel.find((r) => r.type === "notesSlide")?.target;
    const body = notesPart ? findDesc(pkg.xml(notesPart), (x) => x.name === "sp" && phOf(x)?.type === "body") : undefined;
    const notes = body ? shapeText(body).trim() : "";
    const spTree = path(sx, "cSld", "spTree");
    const titleSp = kids(spTree, "sp").find((sp) => ["title", "ctrTitle"].includes(phOf(sp)?.type ?? ""));
    const allText = allDesc(spTree, (x) => x.name === "sp", 2000).map(shapeText).filter(Boolean);
    const title = (titleSp ? shapeText(titleSp) : allText[0] ?? "").replace(/\s+/g, " ").trim();
    const transition = readTransition(findDesc(sx, (x) => x.name === "transition"));
    slides.push({
      part: rel.target, layout, master, hidden: attr(sx, "show") === "0", text: allText.join("\n"), groups: readTiming(sx),
      comments: readComments(pkg, rel.target, authors), ...(notes ? { notes } : {}), ...(title ? { title } : {}), ...(transition ? { transition } : {}),
    });
  }
  // 3. Sections keyed by slide id
  const sections: { name: string; slides: number[] }[] = [];
  for (const sec of kids(findDesc(pres, (x) => x.name === "sectionLst"), "section")) {
    const idx = kids(kid(sec, "sldIdLst"), "sldId").map((s) => ids.indexOf(attr(s, "id") ?? "")).filter((i) => i >= 0);
    const name = attr(sec, "name") ?? "Section";
    sections.push({ name, slides: idx });
    for (const i of idx) slides[i]!.section = name;
  }
  // 4. Custom shows: named lists of slides by relationship id
  const customShows = new Map<string, number[]>();
  for (const cs of kids(kid(pres, "custShowLst"), "custShow")) customShows.set(attr(cs, "name") ?? `Show ${customShows.size + 1}`, kids(kid(cs, "sldLst"), "sld").map((s) => rids.indexOf(attr(s, "r:id") ?? attr(s, "id") ?? "")).filter((i) => i >= 0));
  const core = pkg.xml("docProps/core.xml");
  const title = textOf(kid(core, "title")), author = textOf(kid(core, "creator"));
  // Embedded fonts: plain sfnt or uncompressed EOT parts per style slot (MicroType Express parts are skipped)
  const embeddedFonts: FontFile[] = [];
  for (const e of kids(kid(pres, "embeddedFontLst"), "embeddedFont").slice(0, 64)) {
    const family = attr(kid(e, "font"), "typeface")?.trim();
    if (!family) continue;
    for (const [slot, style] of [["regular", "regular"], ["bold", "bold"], ["italic", "italic"], ["boldItalic", "bold-italic"]] as const) {
      const rel = pkg.relById(rootRel, attr(kid(e, slot), "r:id") ?? attr(kid(e, slot), "id"));
      const data = rel && !rel.external ? pkg.bytes(rel.target) : undefined;
      const sfnt = data && data.length <= MAX_EMBEDDED_FONT_BYTES ? embeddedSfnt(data) : undefined;
      if (sfnt) embeddedFonts.push({ id: `embedded:${rel!.target}`, family, style, bytes: sfnt });
      else if (data) warnings.set("font-not-loaded", (warnings.get("font-not-loaded") ?? 0) + 1);
    }
  }
  return { pkg, size, slides, warnings, sections, fonts: new Set(), customShows, embeddedFonts, ...(title ? { title } : {}), ...(author ? { author } : {}) };
}
