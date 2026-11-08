// Pages (ISO 32000-2 §7.7.3, §8.4, §12.5): the page tree with inherited attributes, boxes, /Rotate and /UserUnit,
// content-stream assembly, annotation appearances, and link targets (URIs, explicit and named destinations).
// Engine: $PDFCRAFT model::pages / Page::{crop, rotation, user_unit, view_matrix} (MAX_USER_UNIT 75,000),
// hayro-syntax page.rs (MAX_PAGE_TREE_DEPTH 256), hayro-interpret interpret/mod.rs (annotation appearance matrix),
// render inspect/navigation.rs (destinations, named destinations, links).

import type { LinkRegion, LinkTarget, RectPt } from "@viewdocs/core";
import type { DisplayOp, PageDisplay } from "./display.js";
import type { PdfDocument } from "./document.js";
import { IDENTITY, PdfPath, applyMatrix, multiply, type Matrix } from "./geometry.js";
import { Interpreter, newBudget, type InterpContext } from "./interp.js";
import { PdfName, PdfRef, PdfStream, PdfString, isArray, isDict, numberOf, textOf, type PdfDict, type PdfObj } from "./objects.js";
import type { PlacedGlyph } from "./text.js";

/** A page with its inherited attributes resolved. */
export interface PdfPageInfo {
  readonly dict: PdfDict;
  /** Object number of the page dictionary (links and bookmarks name pages by it); -1 when the page is a direct object. */
  readonly num: number;
  readonly resources: PdfDict | undefined;
  /** Crop box in user space [x0, y0, x1, y1]. */
  readonly box: readonly [number, number, number, number];
  readonly rotate: 0 | 90 | 180 | 270;
  readonly userUnit: number;
  /** Displayed size in points. */
  readonly width: number;
  readonly height: number;
  /** User space → page space (points, y down, after rotation). */
  readonly matrix: Matrix;
}

/** Depth limit of the page tree. Engine: hayro MAX_PAGE_TREE_DEPTH. */
const MAX_TREE_DEPTH = 256;
/** Largest /UserUnit honoured (anything above or below 1 is ignored). Engine: hayro MAX_USER_UNIT. */
const MAX_USER_UNIT = 75_000;
/** Default page: US Letter. */
const LETTER: readonly [number, number, number, number] = [0, 0, 612, 792];

/** A normalised rectangle from an array of four numbers, or undefined. */
function rectOf(doc: PdfDocument, o: PdfObj): readonly [number, number, number, number] | undefined {
  const a = doc.resolve(o);
  if (!isArray(a) || a.length < 4) return undefined;
  // All four entries must be numbers; the corners may come in any order, so they are normalised
  const n = a.slice(0, 4).map((x) => numberOf(doc.resolve(x)));
  if (n.some((x) => x === undefined)) return undefined;
  const [x0, y0, x1, y1] = n as number[];
  return [Math.min(x0!, x1!), Math.min(y0!, y1!), Math.max(x0!, x1!), Math.max(y0!, y1!)];
}

/** The pages in order. Cycles are cut by a seen-set; the leaf count is capped (`truncated` reports it). */
export function collectPages(doc: PdfDocument, maxPages: number): { readonly pages: PdfPageInfo[]; readonly truncated: boolean } {
  const root = doc.dict(doc.dict(doc.trailer.get("Root"))?.get("Pages"));
  const pages: PdfPageInfo[] = [];
  const seen = new Set<number>();
  let truncated = false;
  /** Inherited attributes passed down the tree. */
  interface Inh { readonly resources: PdfObj; readonly media: PdfObj; readonly crop: PdfObj; readonly rotate: PdfObj }
  const visit = (node: PdfDict, num: number, inh: Inh, depth: number): void => {
    if (depth > MAX_TREE_DEPTH || truncated) return;
    // Attributes defined on this node override what its ancestors passed down
    const here: Inh = {
      resources: node.get("Resources") ?? inh.resources, media: node.get("MediaBox") ?? inh.media, crop: node.get("CropBox") ?? inh.crop, rotate: node.get("Rotate") ?? inh.rotate,
    };
    const kids = doc.resolve(node.get("Kids"));
    // A node with /Kids is intermediate; anything else is a page (damaged trees omit /Type)
    if (isArray(kids)) {
      for (const k of kids) {
        const kn = k instanceof PdfRef ? k.num : -1;
        // A node reached twice (a cycle or a shared subtree) is visited once
        if (kn >= 0) { if (seen.has(kn)) continue; seen.add(kn); }
        const kd = doc.dict(k);
        if (kd) visit(kd, kn, here, depth + 1);
        if (truncated) return;
      }
      return;
    }
    // The leaf cap bounds how many pages are built (the caller reports truncation)
    if (pages.length >= maxPages) { truncated = true; return; }
    pages.push(makePage(doc, node, num, here));
  };
  if (root) visit(root, -1, { resources: undefined, media: undefined, crop: undefined, rotate: undefined }, 0);
  // A broken page tree: fall back to every object that says it is a page, in object-number order
  if (pages.length === 0) {
    for (const num of doc.objectNumbers()) {
      const d = doc.dict(new PdfRef(num, 0));
      if (d && doc.name(d, "Type") === "Page" && pages.length < maxPages) pages.push(makePage(doc, d, num, { resources: d.get("Resources"), media: d.get("MediaBox"), crop: d.get("CropBox"), rotate: d.get("Rotate") }));
    }
    if (pages.length > 0) doc.warn("repaired");
  }
  return { pages, truncated };
}

/** Builds the page record: boxes, rotation, user unit, size and the base matrix. */
function makePage(doc: PdfDocument, node: PdfDict, num: number, inh: { readonly resources: PdfObj; readonly media: PdfObj; readonly crop: PdfObj; readonly rotate: PdfObj }): PdfPageInfo {
  // The media box defaults to Letter; the crop box to the media box and is clipped to it
  let media = rectOf(doc, inh.media) ?? LETTER;
  if (media[2] - media[0] < 1 || media[3] - media[1] < 1) media = LETTER;
  const crop = rectOf(doc, inh.crop);
  let box = media;
  if (crop) {
    const c: [number, number, number, number] = [Math.max(media[0], crop[0]), Math.max(media[1], crop[1]), Math.min(media[2], crop[2]), Math.min(media[3], crop[3])];
    if (c[2] - c[0] >= 1 && c[3] - c[1] >= 1) box = c;
  }
  // /Rotate: only multiples of 90 count; others read as 0 (as the reference does)
  const rot = numberOf(doc.resolve(inh.rotate)) ?? 0;
  const r = ((Math.trunc(rot) % 360) + 360) % 360;
  const rotate = (r % 90 === 0 ? r : 0) as 0 | 90 | 180 | 270;
  // /UserUnit: the page's own entry from 1 up to 75,000; anything else is 1
  const uu = doc.num(node, "UserUnit");
  const userUnit = uu !== undefined && uu >= 1 && uu <= MAX_USER_UNIT ? uu : 1;
  const bw = (box[2] - box[0]) * userUnit, bh = (box[3] - box[1]) * userUnit;
  const u = userUnit;
  // User space → points with the origin at the top left of the displayed page
  let matrix: Matrix;
  switch (rotate) {
    case 90: matrix = [0, u, u, 0, -box[1] * u, -box[0] * u]; break;
    case 180: matrix = [-u, 0, 0, u, box[2] * u, -box[1] * u]; break;
    case 270: matrix = [0, -u, -u, 0, box[3] * u, box[2] * u]; break;
    default: matrix = [u, 0, 0, -u, -box[0] * u, box[3] * u];
  }
  const swap = rotate === 90 || rotate === 270;
  return { dict: node, num, resources: doc.dict(inh.resources), box, rotate, userUnit, width: swap ? bh : bw, height: swap ? bw : bh, matrix };
}

/** Object numbers of optional-content groups that are off in the default configuration (/OCProperties /D). */
export function hiddenGroups(doc: PdfDocument): ReadonlySet<number> {
  const out = new Set<number>();
  // The default configuration /D of the optional-content properties decides what is off when the file opens
  const props = doc.dict(doc.dict(doc.trailer.get("Root"))?.get("OCProperties"));
  const cfg = doc.dict(props?.get("D"));
  if (!props || !cfg) return out;
  // Groups are named by reference: only the object numbers are kept
  const refs = (key: string, d: PdfDict): number[] => {
    const a = doc.resolve(d.get(key));
    return isArray(a) ? a.filter((x): x is PdfRef => x instanceof PdfRef).map((x) => x.num) : [];
  };
  // BaseState OFF turns every group off except those listed in /ON; otherwise only /OFF groups are off
  if (doc.name(cfg, "BaseState") === "OFF") {
    const on = new Set(refs("ON", cfg));
    for (const n of refs("OCGs", props)) if (!on.has(n)) out.add(n);
  }
  for (const n of refs("OFF", cfg)) out.add(n);
  return out;
}

/** Concatenated decoded content streams of a page (separated by a newline, as the spec requires between streams). */
export function pageContent(doc: PdfDocument, page: PdfPageInfo, maxBytes: number): Uint8Array {
  // /Contents is one stream or an array of streams that together form one content stream
  const c = doc.resolve(page.dict.get("Contents"));
  const streams: PdfStream[] = [];
  if (c instanceof PdfStream) streams.push(c);
  else if (isArray(c)) for (const e of c.slice(0, 4096)) { const s = doc.resolve(e); if (s instanceof PdfStream) streams.push(s); }
  const parts: Uint8Array[] = [];
  let total = 0;
  // Decode each stream; a damaged one is skipped, and the total is bounded
  for (const s of streams) {
    let b: Uint8Array;
    try { b = doc.bytes(s, Math.max(0, maxBytes - total)); } catch { doc.warn("part-missing"); continue; }
    total += b.length + 1;
    if (total > maxBytes) break;
    parts.push(b);
  }
  // Join the streams with a line feed between them (a token may not span two streams)
  const out = new Uint8Array(total);
  let o = 0;
  for (const p of parts) { out.set(p, o); o += p.length; out[o++] = 10; }
  return out.subarray(0, o);
}

/** The result of interpreting a page. */
export interface InterpretedPage { readonly display: PageDisplay; readonly glyphs: readonly PlacedGlyph[] }

/** Interprets a page: its content, then its annotation appearances. */
export function interpretPage(ctx: InterpContext, page: PdfPageInfo): InterpretedPage {
  const doc = ctx.doc;
  const budget = newBudget(doc.limits.maxOperators, doc.limits.maxPageBytes);
  // The page content runs first; its display list and text placements are the base of the result
  const main = new Interpreter(ctx, page.matrix, budget);
  const content = pageContent(doc, page, doc.limits.maxPageBytes);
  main.run(content, page.resources);
  const ops: DisplayOp[] = [...main.ops];
  const glyphs: PlacedGlyph[] = [...main.text.glyphs];
  // Annotations draw after the page content, each from its normal appearance stream
  for (const an of annotations(doc, page)) {
    if (budget.stopped) break;
    const sub = new Interpreter(ctx, page.matrix, budget);
    try { drawAnnotation(ctx, sub, page, an); } catch { doc.warn("object-not-drawn"); }
    ops.push(...sub.ops);
    glyphs.push(...sub.text.glyphs);
  }
  return { display: { width: page.width, height: page.height, ops }, glyphs };
}

/** The page's annotation dictionaries that should be shown (not hidden, not popups). */
function annotations(doc: PdfDocument, page: PdfPageInfo): PdfDict[] {
  // The annotation list is bounded: a hostile page could list millions
  const a = doc.resolve(page.dict.get("Annots"));
  if (!isArray(a)) return [];
  const out: PdfDict[] = [];
  for (const e of a.slice(0, 20_000)) {
    const d = doc.dict(e);
    if (!d) continue;
    const flags = doc.num(d, "F") ?? 0;
    // Hidden (bit 2) and NoView (bit 6) annotations are not shown; popups have no appearance of their own
    if ((flags & 2) !== 0 || (flags & 32) !== 0 || doc.name(d, "Subtype") === "Popup") continue;
    out.push(d);
  }
  return out;
}

/** The normal appearance stream of an annotation: /AP /N, or the state of /N chosen by /AS. */
function appearanceOf(doc: PdfDocument, an: PdfDict): PdfStream | undefined {
  // /AP /N is the normal appearance: a stream, or a dictionary of states chosen by /AS
  const ap = doc.dict(an.get("AP"));
  const n = doc.resolve(ap?.get("N"));
  if (n instanceof PdfStream) return n;
  // A state dictionary needs /AS to say which state shows (checkboxes, radio buttons)
  if (isDict(n)) {
    const state = doc.name(an, "AS");
    const s = state !== undefined ? doc.resolve(n.get(state)) : undefined;
    return s instanceof PdfStream ? s : undefined;
  }
  return undefined;
}

/** Draws one annotation: its appearance fitted into /Rect (ISO 32000-2 §12.5.5), or a fallback for Highlight. */
function drawAnnotation(ctx: InterpContext, it: Interpreter, page: PdfPageInfo, an: PdfDict): void {
  const doc = ctx.doc;
  const rect = rectOf(doc, an.get("Rect"));
  if (!rect) return;
  const ap = appearanceOf(doc, an);
  if (!ap) { if (doc.name(an, "Subtype") === "Highlight") drawHighlight(ctx, it, page, an); return; }
  // Algorithm 8.1: transform the appearance's /BBox by its /Matrix, then map that box onto /Rect
  const bb = rectOf(doc, ap.dict.get("BBox")) ?? [0, 0, rect[2] - rect[0], rect[3] - rect[1]];
  const m = doc.array(ap.dict, "Matrix")?.map((x) => numberOf(x) ?? 0);
  const fm: Matrix = m && m.length === 6 ? [m[0]!, m[1]!, m[2]!, m[3]!, m[4]!, m[5]!] : IDENTITY;
  const cs = [applyMatrix(fm, bb[0], bb[1]), applyMatrix(fm, bb[2], bb[1]), applyMatrix(fm, bb[2], bb[3]), applyMatrix(fm, bb[0], bb[3])];
  const tx0 = Math.min(...cs.map((c) => c[0])), tx1 = Math.max(...cs.map((c) => c[0])), ty0 = Math.min(...cs.map((c) => c[1])), ty1 = Math.max(...cs.map((c) => c[1]));
  const sx = tx1 - tx0 > 1e-9 ? (rect[2] - rect[0]) / (tx1 - tx0) : 1, sy = ty1 - ty0 > 1e-9 ? (rect[3] - rect[1]) / (ty1 - ty0) : 1;
  // A box collapsed to a line shows nothing (the reference skips it too)
  if (!(rect[2] - rect[0] > 0 && rect[3] - rect[1] > 0)) return;
  const a: Matrix = [sx, 0, 0, sy, rect[0] - tx0 * sx, rect[1] - ty0 * sy];
  it.drawForm(ap, multiply(a, page.matrix), page.resources);
}

/** A Highlight without an appearance: its quadrilaterals filled with the annotation colour, multiplied onto the page. */
function drawHighlight(ctx: InterpContext, it: Interpreter, page: PdfPageInfo, an: PdfDict): void {
  const doc = ctx.doc;
  // Highlights without an appearance are drawn from /QuadPoints in the annotation colour /C (default yellow)
  const q = doc.array(an, "QuadPoints")?.map((x) => numberOf(x) ?? 0) ?? [];
  const c = doc.array(an, "C")?.map((x) => numberOf(x) ?? 0);
  const rgb: [number, number, number] = c && c.length >= 3 ? [Math.round(c[0]! * 255), Math.round(c[1]! * 255), Math.round(c[2]! * 255)] : [255, 255, 0];
  // Each quadrilateral is eight numbers (x1 y1 … x4 y4); the stored order is Z-shaped: points 1, 2, 4, 3 walk the outline
  for (let i = 0; i + 7 < q.length && i < 8 * 2000; i += 8) {
    const p = new PdfPath();
    const pts = [[q[i]!, q[i + 1]!], [q[i + 2]!, q[i + 3]!], [q[i + 6]!, q[i + 7]!], [q[i + 4]!, q[i + 5]!]].map(([x, y]) => applyMatrix(page.matrix, x!, y!));
    p.moveTo(pts[0]![0], pts[0]![1]); p.lineTo(pts[1]![0], pts[1]![1]); p.lineTo(pts[2]![0], pts[2]![1]); p.lineTo(pts[3]![0], pts[3]![1]); p.close();
    it.ops.push({ t: "fill", path: p, evenOdd: false, paint: { kind: "rgb", color: rgb }, clip: undefined, alpha: 1, blend: "Multiply", mask: undefined });
  }
}

// ---- links and destinations -----------------------------------------------------------------------------

/** Resolves destinations to page indexes. */
export class Destinations {
  constructor(private readonly doc: PdfDocument, private readonly pageIndex: ReadonlyMap<number, number>) {}

  /** The page index of an explicit destination array `[page /Fit …]` (the page may be a reference, or a number for remote ones). */
  explicit(o: PdfObj): number | undefined {
    const a = this.doc.resolve(o);
    if (!isArray(a) || a.length === 0) return undefined;
    const p = a[0];
    // A reference to a page object (the usual case)
    if (p instanceof PdfRef) return this.pageIndex.get(p.num);
    return undefined;
  }

  /** The page index of a destination given as an array, a name, a string, or a dictionary with /D (named destinations). */
  resolve(o: PdfObj, depth = 0): number | undefined {
    // Named destinations may chain through dictionaries and names; the depth bound stops cycles
    if (depth > 4) return undefined;
    const v = this.doc.resolve(o);
    // An array is an explicit destination; a dictionary holds one under /D; a name or string is looked up
    if (isArray(v)) return this.explicit(v);
    if (isDict(v)) return this.resolve(v.get("D"), depth + 1);
    if (v instanceof PdfName) return this.named(v.name, depth);
    if (v instanceof PdfString) return this.named(String.fromCharCode(...v.bytes), depth);
    return undefined;
  }

  /** Looks a named destination up in the catalog's /Dests dictionary, then in the /Names /Dests name tree. */
  private named(name: string, depth: number): number | undefined {
    // Names live in the catalog's /Dests dictionary (old style) or the /Names /Dests name tree (new style)
    const root = this.doc.dict(this.doc.trailer.get("Root"));
    const dests = this.doc.dict(root?.get("Dests"));
    // The old-style /Dests dictionary maps names straight to destinations
    const direct = dests?.get(name);
    if (direct !== undefined) return this.resolve(direct, depth + 1);
    const tree = this.doc.dict(this.doc.dict(root?.get("Names"))?.get("Dests"));
    const found = tree ? this.searchTree(tree, name, 0, new Set()) : undefined;
    return found === undefined ? undefined : this.resolve(found, depth + 1);
  }

  /** Searches a name tree for a key: /Names pairs at the leaves, /Kids with /Limits inside (depth- and cycle-bounded). */
  private searchTree(node: PdfDict, key: string, depth: number, seen: Set<PdfDict>): PdfObj {
    if (depth > 32 || seen.has(node)) return undefined;
    seen.add(node);
    // A leaf holds sorted (key, destination) pairs
    const names = this.doc.resolve(node.get("Names"));
    if (isArray(names)) {
      for (let i = 0; i + 1 < names.length; i += 2) {
        const k = this.doc.resolve(names[i]);
        if (k instanceof PdfString && String.fromCharCode(...k.bytes) === key) return names[i + 1];
      }
    }
    // An inner node holds children, each limited to a key range
    const kids = this.doc.resolve(node.get("Kids"));
    if (isArray(kids)) {
      for (const kid of kids.slice(0, 4096)) {
        const kd = this.doc.dict(kid);
        if (!kd) continue;
        // /Limits [lo hi] prune subtrees that cannot hold the key
        const lim = this.doc.array(kd, "Limits");
        if (lim && lim.length >= 2 && lim[0] instanceof PdfString && lim[1] instanceof PdfString) {
          const lo = String.fromCharCode(...lim[0].bytes), hi = String.fromCharCode(...lim[1].bytes);
          if (key < lo || key > hi) continue;
        }
        const r = this.searchTree(kd, key, depth + 1, seen);
        if (r !== undefined) return r;
      }
    }
    return undefined;
  }
}

/** The link regions of a page: /Link annotations with a URI or a destination in this document. */
export function pageLinks(doc: PdfDocument, page: PdfPageInfo, dests: Destinations): LinkRegion[] {
  const out: LinkRegion[] = [];
  for (const an of annotations(doc, page)) {
    if (doc.name(an, "Subtype") !== "Link") continue;
    const r = rectOf(doc, an.get("Rect"));
    if (!r) continue;
    // Links with no usable target (remote files, launches, scripts) are not offered at all
    const target = linkTarget(doc, an, dests);
    if (!target) continue;
    // Rect (user space) → page space bounding box
    const p0 = applyMatrix(page.matrix, r[0], r[1]), p1 = applyMatrix(page.matrix, r[2], r[3]);
    const rect: RectPt = { x: Math.min(p0[0], p1[0]), y: Math.min(p0[1], p1[1]), w: Math.abs(p1[0] - p0[0]), h: Math.abs(p1[1] - p0[1]) };
    out.push({ rect, target });
  }
  return out;
}

/** The target of a link annotation. Only URI and GoTo actions (and /Dest) are honoured; every other action is dropped. */
function linkTarget(doc: PdfDocument, an: PdfDict, dests: Destinations): LinkTarget | undefined {
  // An /A action wins over /Dest; only URI and GoTo are understood, every other action is dropped (convention §11.4)
  const action = doc.dict(an.get("A"));
  if (action) {
    const s = doc.name(action, "S");
    if (s === "URI") {
      const u = doc.resolve(action.get("URI"));
      return u instanceof PdfString ? { kind: "url", url: textOf(u) } : undefined;
    }
    if (s === "GoTo") { const i = dests.resolve(action.get("D")); return i === undefined ? undefined : { kind: "page", page: i }; }
    return undefined;
  }
  // Without an action, /Dest is a direct destination
  const d = an.get("Dest");
  if (d !== undefined) { const i = dests.resolve(d); return i === undefined ? undefined : { kind: "page", page: i }; }
  return undefined;
}
