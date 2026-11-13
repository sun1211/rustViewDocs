// The content-stream interpreter (ISO 32000-2 §8–9): runs a page's operators and records a display list plus text
// placements. Graphics state, paths and clipping, colour (including patterns and shadings), text, images, form XObjects,
// transparency parameters, soft masks and optional content. Everything is bounded: operator count, display-op count,
// graphics-state depth, form/pattern/glyph nesting, and decoded bytes per page.
// Engine: hayro-interpret interpret/{mod,state,path,text}.rs, context.rs (MAX_SAVED_STATES 4096,
// MAX_NESTED_INTERPRETATION_DEPTH 50, MAX_PAGE_CONTENT), x_object.rs, pattern.rs, soft_mask.rs, ocg.rs.

import type { FontDb } from "../fonts/font-db.js";
import { DEVICE_CMYK, DEVICE_GRAY, DEVICE_RGB, parseColorSpace, type ColorSpace, type Rgb } from "./colorspace.js";
import type { JpegScale } from "../image/jpeg.js";
import type { PictureKeeper } from "../image/picture-cache.js";
import type { BlendMode, Clip, DisplayOp, ImageRef, OpBase, Paint, PdfImage, Shading, SoftMask, TilingPattern } from "./display.js";
import type { PdfDocument } from "./document.js";
import { IDENTITY, PdfPath, applyMatrix, meanScale, multiply, type Matrix } from "./geometry.js";
import { decodePdfImage, expandInlineDict, isReducibleJpeg } from "./image.js";
import { PdfKeyword, PdfName, PdfRef, PdfStream, PdfString, dictOf, isArray, numberOf, type PdfDict, type PdfObj } from "./objects.js";
import { Lexer, indexOfBytes } from "./parser.js";
import { loadFont, type PdfFont, type PdfGlyph } from "./font/font.js";
import { parseShading } from "./shading.js";
import { TextCollector } from "./text.js";

/** Shared, per-document interpreter inputs. */
export interface InterpContext {
  readonly doc: PdfDocument;
  readonly fonts: FontDb;
  /** Loaded fonts by their dictionary (stable per document, so one entry per font object). */
  readonly fontCache: WeakMap<PdfDict, PdfFont | undefined>;
  /** Object numbers of optional-content groups that are off in the default configuration. */
  readonly hiddenOcgs: ReadonlySet<number>;
  /** The engine's picture budget: decoded images are kept there instead of for as long as their page stays interpreted. */
  readonly pictures?: PictureKeeper | undefined;
  /** Whether JPEGs drawn small may be decoded at reduced size (the engine option; default yes). */
  readonly reducedJpeg?: boolean | undefined;
}

/** Mutable counters shared by one page's interpreters (nested forms, patterns and glyphs draw into the same budget). */
export interface Budget { operators: number; bytes: number; ops: number; stopped: boolean }

/** A fill or stroke colour: its space, components, RGB and (for pattern spaces) the selected pattern. */
interface PaintState { readonly space: ColorSpace; readonly comps: readonly number[]; readonly rgb: Rgb; readonly pattern: PdfObj; readonly patternName: string | undefined }

/** The graphics state. Saved by value (`q`) and restored by assignment (`Q`). */
interface GState {
  ctm: Matrix;
  clip: Clip | undefined;
  fill: PaintState;
  stroke: PaintState;
  lineWidth: number; cap: number; join: number; miter: number; dash: readonly number[]; phase: number;
  ca: number; CA: number; blend: BlendMode;
  smask: SoftMask | undefined;
  font: PdfFont | undefined; fontSize: number; tc: number; tw: number; th: number; tl: number; rise: number; tmode: number;
}

/** Limits (named, convention §11.2). */
const MAX_STATES = 4096;
const MAX_FORM_DEPTH = 24;
const MAX_OPERANDS = 256;
const MAX_DISPLAY_OPS = 1_500_000;
const BLEND_MODES: ReadonlySet<string> = new Set(["Multiply", "Screen", "Overlay", "Darken", "Lighten", "ColorDodge", "ColorBurn", "HardLight", "SoftLight", "Difference", "Exclusion"]);

/** Fresh page budget. */
export function newBudget(maxOperators: number, maxBytes: number): Budget {
  return { operators: maxOperators, bytes: maxBytes, ops: MAX_DISPLAY_OPS, stopped: false };
}

/** Initial paint: black in DeviceGray. */
const BLACK: PaintState = { space: DEVICE_GRAY, comps: [0], rgb: [0, 0, 0], pattern: undefined, patternName: undefined };

/** The interpreter of one content stream hierarchy (a page, an annotation appearance, a pattern cell or a soft-mask group). */
export class Interpreter {
  readonly ops: DisplayOp[] = [];
  readonly text = new TextCollector();
  private gs: GState;
  private readonly stack: GState[] = [];
  private resources: PdfDict | undefined;
  private path = new PdfPath();
  private cx = 0;
  private cy = 0;
  private sx = 0;
  private sy = 0;
  private pendingClip: "nz" | "eo" | undefined;
  private tm: Matrix = IDENTITY;
  private tlm: Matrix = IDENTITY;
  private textClip: PdfPath | undefined;
  /** Marked-content stack: true entries hide everything until their `EMC`. */
  private readonly marks: boolean[] = [];
  private hidden = 0;
  private formDepth = 0;
  /** Set by `d1` in a Type 3 glyph procedure: colour operators are ignored (the glyph is a stencil). */
  private ignoreColor = false;
  /** Matrix patterns of this stream are relative to (the default coordinate system of the page or form). */
  private patternBase: Matrix;

  constructor(private readonly ctx: InterpContext, base: Matrix, private readonly budget: Budget, depth = 0) {
    // Nested interpreters (forms, patterns, glyphs, masks) inherit the depth so the recursion limits hold across all of them
    this.formDepth = depth;
    this.patternBase = base;
    // Start from the PDF defaults: black, 1 pt lines, butt caps, miter joins, fully opaque, Normal blending
    this.gs = {
      ctm: base, clip: undefined, fill: BLACK, stroke: BLACK,
      lineWidth: 1, cap: 0, join: 0, miter: 10, dash: [], phase: 0, ca: 1, CA: 1, blend: "Normal", smask: undefined,
      font: undefined, fontSize: 0, tc: 0, tw: 0, th: 1, tl: 0, rise: 0, tmode: 0,
    };
  }

  /** Interprets a content stream with the given resources. */
  run(content: Uint8Array, resources: PdfDict | undefined): void {
    const saved = this.resources;
    this.resources = resources ?? this.resources;
    // The stream's resources apply while it runs; the caller's come back afterwards (forms nest)
    const lex = new Lexer(content);
    let args: PdfObj[] = [];
    // Operands accumulate until an operator; the budgets stop runaway pages
    for (let guard = 0; !this.budget.stopped; guard++) {
      if (lex.atEnd()) break;
      const t = lex.readObject(false);
      if (!(t instanceof PdfKeyword)) { if (args.length < MAX_OPERANDS) args.push(t); continue; }
      // The operator and display-op budgets end the whole page rather than letting a hostile stream run on
      if (--this.budget.operators < 0 || this.budget.ops <= 0) { this.stop(); break; }
      if (t.word === "BI") this.inlineImage(lex);
      else this.operator(t.word, args);
      args = [];
    }
    this.resources = saved;
  }

  /** Stops interpretation for the whole page and records why. */
  private stop(): void {
    if (!this.budget.stopped) { this.budget.stopped = true; this.ctx.doc.warn("object-not-drawn"); }
  }

  /** Draws a form XObject (an annotation appearance, for example) with `ctm` as the matrix in force before its own /Matrix. */
  drawForm(form: PdfStream, ctm: Matrix, resources: PdfDict | undefined): void {
    this.gs.ctm = ctm;
    this.resources = resources;
    this.doForm(form);
  }

  // ---- helpers -------------------------------------------------------------------------------------------

  private num(a: readonly PdfObj[], i: number): number {
    const v = a[i];
    return typeof v === "number" && Number.isFinite(v) ? v : 0;
  }

  /** A named resource of the given category, resolved. */
  private lookup(kind: string, name: string): PdfObj {
    const cat = this.ctx.doc.dict(this.resources?.get(kind));
    return this.ctx.doc.resolve(cat?.get(name));
  }

  /** Fields shared by every op, from the current state. */
  private base(stroke: boolean): OpBase {
    const g = this.gs;
    return { clip: g.clip, alpha: stroke ? g.CA : g.ca, blend: g.blend, mask: g.smask };
  }

  private push(op: DisplayOp): void {
    if (this.hidden > 0) return;
    this.ops.push(op);
    this.budget.ops--;
  }

  // ---- operators -----------------------------------------------------------------------------------------

  private operator(op: string, a: readonly PdfObj[]): void {
    const g = this.gs;
    switch (op) {
      // Graphics state
      case "q": if (this.stack.length < MAX_STATES) this.stack.push({ ...g }); break;
      case "Q": { const s = this.stack.pop(); if (s) this.gs = s; break; }
      case "cm": this.gs.ctm = multiply([this.num(a, 0), this.num(a, 1), this.num(a, 2), this.num(a, 3), this.num(a, 4), this.num(a, 5)], g.ctm); break;
      case "w": g.lineWidth = Math.abs(this.num(a, 0)); break;
      case "J": g.cap = this.num(a, 0); break;
      case "j": g.join = this.num(a, 0); break;
      case "M": g.miter = Math.max(1, this.num(a, 0)); break;
      case "d": {
        const arr = isArray(a[0]) ? (a[0] as readonly PdfObj[]).map((x) => (typeof x === "number" ? Math.abs(x) : 0)).slice(0, 32) : [];
        // An all-zero pattern means solid
        g.dash = arr.some((x) => x > 0) ? arr : [];
        g.phase = this.num(a, 1);
        break;
      }
      case "gs": this.extGState(this.lookup("ExtGState", (a[0] as PdfName | undefined)?.name ?? "")); break;
      case "ri": case "i": case "sh": if (op === "sh") this.shadeOp(a); break;
      // Path construction
      case "m": { const [x, y] = applyMatrix(g.ctm, this.num(a, 0), this.num(a, 1)); this.path.moveTo(x, y); this.cx = this.sx = x; this.cy = this.sy = y; break; }
      case "l": { const [x, y] = applyMatrix(g.ctm, this.num(a, 0), this.num(a, 1)); this.ensureStart(); this.path.lineTo(x, y); this.cx = x; this.cy = y; break; }
      case "c": {
        const [x1, y1] = applyMatrix(g.ctm, this.num(a, 0), this.num(a, 1)), [x2, y2] = applyMatrix(g.ctm, this.num(a, 2), this.num(a, 3)), [x3, y3] = applyMatrix(g.ctm, this.num(a, 4), this.num(a, 5));
        this.ensureStart(); this.path.curveTo(x1, y1, x2, y2, x3, y3); this.cx = x3; this.cy = y3; break;
      }
      case "v": {
        const [x2, y2] = applyMatrix(g.ctm, this.num(a, 0), this.num(a, 1)), [x3, y3] = applyMatrix(g.ctm, this.num(a, 2), this.num(a, 3));
        this.ensureStart(); this.path.curveTo(this.cx, this.cy, x2, y2, x3, y3); this.cx = x3; this.cy = y3; break;
      }
      case "y": {
        const [x1, y1] = applyMatrix(g.ctm, this.num(a, 0), this.num(a, 1)), [x3, y3] = applyMatrix(g.ctm, this.num(a, 2), this.num(a, 3));
        this.ensureStart(); this.path.curveTo(x1, y1, x3, y3, x3, y3); this.cx = x3; this.cy = y3; break;
      }
      case "h": this.path.close(); this.cx = this.sx; this.cy = this.sy; break;
      // A rectangle is four corners in page space (the CTM already includes the page's base matrix)
      case "re": {
        const x = this.num(a, 0), y = this.num(a, 1), w = this.num(a, 2), h = this.num(a, 3);
        const p0 = applyMatrix(g.ctm, x, y), p1 = applyMatrix(g.ctm, x + w, y), p2 = applyMatrix(g.ctm, x + w, y + h), p3 = applyMatrix(g.ctm, x, y + h);
        this.path.moveTo(p0[0], p0[1]); this.path.lineTo(p1[0], p1[1]); this.path.lineTo(p2[0], p2[1]); this.path.lineTo(p3[0], p3[1]); this.path.close();
        this.cx = this.sx = p0[0]; this.cy = this.sy = p0[1];
        break;
      }
      // Path painting
      case "S": this.paintPath(false, false, true, false); break;
      case "s": this.paintPath(false, false, true, true); break;
      case "f": case "F": this.paintPath(true, false, false, false); break;
      case "f*": this.paintPath(true, true, false, false); break;
      case "B": this.paintPath(true, false, true, false); break;
      case "B*": this.paintPath(true, true, true, false); break;
      case "b": this.paintPath(true, false, true, true); break;
      case "b*": this.paintPath(true, true, true, true); break;
      case "n": this.paintPath(false, false, false, false); break;
      // W and W* only mark the path; the clip takes effect after the next painting operator
      case "W": this.pendingClip = "nz"; break;
      case "W*": this.pendingClip = "eo"; break;
      // Colour
      case "g": this.setDevice(false, DEVICE_GRAY, a); break;
      case "G": this.setDevice(true, DEVICE_GRAY, a); break;
      case "rg": this.setDevice(false, DEVICE_RGB, a); break;
      case "RG": this.setDevice(true, DEVICE_RGB, a); break;
      case "k": this.setDevice(false, DEVICE_CMYK, a); break;
      case "K": this.setDevice(true, DEVICE_CMYK, a); break;
      case "cs": case "CS": this.setSpace(op === "CS", a[0]); break;
      case "sc": case "scn": this.setColor(false, a); break;
      case "SC": case "SCN": this.setColor(true, a); break;
      // Text
      case "BT": this.tm = IDENTITY; this.tlm = IDENTITY; break;
      case "ET": this.endText(); break;
      case "Tc": g.tc = this.num(a, 0); break;
      case "Tw": g.tw = this.num(a, 0); break;
      case "Tz": g.th = this.num(a, 0) / 100; break;
      case "TL": g.tl = this.num(a, 0); break;
      case "Tr": g.tmode = Math.max(0, Math.min(7, Math.trunc(this.num(a, 0)))); break;
      case "Ts": g.rise = this.num(a, 0); break;
      case "Tf": this.setFont(a); break;
      case "Td": this.moveText(this.num(a, 0), this.num(a, 1)); break;
      case "TD": g.tl = -this.num(a, 1); this.moveText(this.num(a, 0), this.num(a, 1)); break;
      // Tm replaces both the text matrix and the text line matrix
      case "Tm": this.tm = this.tlm = [this.num(a, 0), this.num(a, 1), this.num(a, 2), this.num(a, 3), this.num(a, 4), this.num(a, 5)]; break;
      case "T*": this.moveText(0, -g.tl); break;
      case "Tj": this.showText(a[0]); break;
      case "'": this.moveText(0, -g.tl); this.showText(a[0]); break;
      case "\"": g.tw = this.num(a, 0); g.tc = this.num(a, 1); this.moveText(0, -g.tl); this.showText(a[2]); break;
      case "TJ": this.showArray(a[0]); break;
      // d0 declares only the glyph width; d1 also marks the glyph as an uncoloured stencil (colour operators are then ignored)
      case "d0": break;
      case "d1": this.ignoreColor = true; break;
      // XObjects and marked content
      case "Do": this.doXObject(a[0]); break;
      case "BMC": this.marks.push(false); break;
      case "BDC": this.beginMarked(a); break;
      case "EMC": { const h = this.marks.pop(); if (h) this.hidden--; break; }
      default: break;
    }
  }

  /** Starts a subpath at the current point when a line or curve arrives without a `m` (damaged streams). */
  private ensureStart(): void {
    if (this.path.empty) { this.path.moveTo(this.cx, this.cy); this.sx = this.cx; this.sy = this.cy; }
  }

  // ---- painting ------------------------------------------------------------------------------------------

  /** Fills and/or strokes the current path, applies a pending clip, and clears the path. */
  private paintPath(fill: boolean, evenOdd: boolean, stroke: boolean, close: boolean): void {
    const path = this.path;
    // s, b and b* close the subpath before they paint it
    if (close) path.close();
    if (!path.empty) {
      if (fill) this.fillWith(path, evenOdd);
      if (stroke) this.strokeWith(path);
      // The clip takes effect after the painting operator (ISO 32000-2 §8.5.4)
      if (this.pendingClip) this.gs.clip = { path, evenOdd: this.pendingClip === "eo", parent: this.gs.clip };
    }
    this.pendingClip = undefined;
    this.path = new PdfPath();
  }

  /** Fills a page-space path with the current fill colour or pattern. */
  private fillWith(path: PdfPath, evenOdd: boolean): void {
    const g = this.gs;
    // The paint is a plain colour, a tiling pattern, or a marker meaning a shading pattern (painted as a shade op)
    const paint = this.paintOf(g.fill);
    if (paint === "shading") {
      // Shading pattern: the shading fills the path's area (the path becomes a clip around a shade op)
      const sh = this.shadingPattern(g.fill);
      if (sh) this.push({ ...this.base(false), clip: { path, evenOdd, parent: g.clip }, t: "shade", shading: sh.shading, matrix: sh.matrix });
      return;
    }
    if (paint) this.push({ ...this.base(false), t: "fill", path, evenOdd, paint });
  }

  /** Strokes a path with the current stroke colour. */
  private strokeWith(path: PdfPath): void {
    const g = this.gs;
    const paint = this.paintOf(g.stroke);
    if (paint === "shading") { this.ctx.doc.warn("object-not-drawn"); return; }
    if (!paint) return;
    const k = meanScale(g.ctm);
    // Line width and dashes scale with the transformation; a zero width draws the thinnest line (the rasteriser's minimum)
    this.push({ ...this.base(true), t: "stroke", path, width: g.lineWidth * k, cap: g.cap, join: g.join, miter: g.miter, dash: g.dash.map((d) => d * k), phase: g.phase * k, paint });
  }

  /** The paint for a colour state: RGB, a tiling pattern, "shading" for a shading pattern, or undefined for nothing. */
  private paintOf(ps: PaintState): Paint | "shading" | undefined {
    // Plain colours need no lookup
    if (ps.space.name !== "Pattern") return { kind: "rgb", color: ps.rgb };
    const pat = this.ctx.doc.resolve(ps.pattern);
    const d = dictOf(pat);
    if (!d) return undefined;
    // PatternType 1 is a tiling pattern, 2 a shading pattern
    const type = this.ctx.doc.num(d, "PatternType");
    if (type === 2) return "shading";
    if (type === 1 && pat instanceof PdfStream) { const t = this.tiling(pat, ps); return t ? { kind: "tiling", pattern: t, color: ps.rgb } : undefined; }
    return undefined;
  }

  /** Builds a tiling pattern by interpreting its cell (cached per pattern stream and colour). */
  private tiling(s: PdfStream, ps: PaintState): TilingPattern | undefined {
    const doc = this.ctx.doc;
    const d = s.dict;
    // A tiling pattern needs a bounding box and non-zero steps; hostile values or runaway nesting give no pattern
    const bb = doc.array(d, "BBox")?.map((x) => numberOf(x) ?? 0);
    const xstep = doc.num(d, "XStep") ?? 0, ystep = doc.num(d, "YStep") ?? 0;
    if (!bb || bb.length < 4 || !(Math.abs(xstep) > 0) || !(Math.abs(ystep) > 0) || this.formDepth > MAX_FORM_DEPTH) return undefined;
    const m = doc.array(d, "Matrix")?.map((x) => numberOf(x) ?? 0);
    const pm: Matrix = m && m.length === 6 ? [m[0]!, m[1]!, m[2]!, m[3]!, m[4]!, m[5]!] : IDENTITY;
    // PaintType 2 patterns carry no colour of their own
    const uncolored = doc.num(d, "PaintType") === 2;
    // Cell content runs in pattern space; uncoloured cells are painted with the colour in force when the pattern was selected
    const sub = new Interpreter(this.ctx, IDENTITY, this.budget, this.formDepth + 1);
    if (uncolored) sub.gs = { ...sub.gs, fill: { ...BLACK, rgb: ps.rgb }, stroke: { ...BLACK, rgb: ps.rgb } };
    sub.ignoreColor = uncolored;
    try { sub.run(doc.bytes(s, this.budgetBytes()), doc.dict(d.get("Resources")) ?? this.resources); } catch { this.ctx.doc.warn("object-not-drawn"); return undefined; }
    return {
      bbox: [Math.min(bb[0]!, bb[2]!), Math.min(bb[1]!, bb[3]!), Math.max(bb[0]!, bb[2]!), Math.max(bb[1]!, bb[3]!)], xstep: Math.abs(xstep), ystep: Math.abs(ystep),
      matrix: multiply(pm, this.patternBase), ops: sub.ops, uncolored,
    };
  }

  /** The shading of a shading pattern with its matrix into page space. */
  private shadingPattern(ps: PaintState): { shading: Shading; matrix: Matrix } | undefined {
    const doc = this.ctx.doc;
    const d = dictOf(doc.resolve(ps.pattern));
    if (!d) return undefined;
    // A shading pattern wraps a shading dictionary and may carry its own matrix
    const sh = parseShading(doc, d.get("Shading"), this.resources);
    if (!sh) return undefined;
    const m = doc.array(d, "Matrix")?.map((x) => numberOf(x) ?? 0);
    const pm: Matrix = m && m.length === 6 ? [m[0]!, m[1]!, m[2]!, m[3]!, m[4]!, m[5]!] : IDENTITY;
    // Pattern space maps into page space through the base matrix of the stream that selected the pattern
    return { shading: sh, matrix: multiply(pm, this.patternBase) };
  }

  /** The `sh` operator: the named shading fills the current clip. */
  private shadeOp(a: readonly PdfObj[]): void {
    const name = (a[0] as PdfName | undefined)?.name ?? "";
    const sh = parseShading(this.ctx.doc, this.lookup("Shading", name), this.resources);
    if (sh) this.push({ ...this.base(false), t: "shade", shading: sh, matrix: this.gs.ctm });
  }

  /** Bytes still allowed for decoded content on this page. */
  private budgetBytes(): number {
    return Math.max(0, this.budget.bytes);
  }

  // ---- colour --------------------------------------------------------------------------------------------

  private setDevice(stroke: boolean, space: ColorSpace, a: readonly PdfObj[]): void {
    if (this.ignoreColor) return;
    // Device colour operators (g, rg, k) set the space and the colour together; inside an uncoloured glyph or pattern they are ignored
    const comps = Array.from({ length: space.n }, (_, i) => this.num(a, i));
    const ps: PaintState = { space, comps, rgb: space.toRgb(comps), pattern: undefined, patternName: undefined };
    if (stroke) this.gs.stroke = ps; else this.gs.fill = ps;
  }

  private setSpace(stroke: boolean, nameObj: PdfObj): void {
    if (this.ignoreColor) return;
    // cs and CS select a space by name or array and reset the colour to the space's initial value
    const space = parseColorSpace(this.ctx.doc, nameObj, this.resources);
    if (!space) return;
    const ps: PaintState = { space, comps: space.initial, rgb: space.name === "Pattern" ? [0, 0, 0] : space.toRgb(space.initial), pattern: undefined, patternName: undefined };
    if (stroke) this.gs.stroke = ps; else this.gs.fill = ps;
  }

  private setColor(stroke: boolean, a: readonly PdfObj[]): void {
    if (this.ignoreColor) return;
    // The current space decides how the operands are read (components, or a pattern name after optional components)
    const cur = stroke ? this.gs.stroke : this.gs.fill;
    const space = cur.space;
    let next: PaintState;
    if (space.name === "Pattern") {
      // The last operand names the pattern; numbers before it are the colour for uncoloured patterns
      const last = a[a.length - 1];
      const name = last instanceof PdfName ? last.name : undefined;
      const comps = a.filter((x): x is number => typeof x === "number");
      const rgb: Rgb = space.under && comps.length >= space.under.n ? space.under.toRgb(comps) : cur.rgb;
      next = { space, comps, rgb, pattern: name !== undefined ? this.lookup("Pattern", name) : undefined, patternName: name };
    } else {
      const comps = Array.from({ length: space.n }, (_, i) => this.num(a, i));
      next = { space, comps, rgb: space.toRgb(comps), pattern: undefined, patternName: undefined };
    }
    if (stroke) this.gs.stroke = next; else this.gs.fill = next;
  }

  // ---- ExtGState and soft masks --------------------------------------------------------------------------

  private extGState(o: PdfObj): void {
    const doc = this.ctx.doc;
    const d = dictOf(o);
    if (!d) return;
    const g = this.gs;
    // Each key sets one graphics-state parameter; unknown keys are ignored
    for (const [k, raw] of d) {
      const v = doc.resolve(raw);
      switch (k) {
        case "LW": if (typeof v === "number") g.lineWidth = Math.abs(v); break;
        case "LC": if (typeof v === "number") g.cap = v; break;
        case "LJ": if (typeof v === "number") g.join = v; break;
        case "ML": if (typeof v === "number") g.miter = Math.max(1, v); break;
        case "D": if (isArray(v) && isArray(doc.resolve(v[0]))) { const arr = (doc.resolve(v[0]) as readonly PdfObj[]).map((x) => numberOf(doc.resolve(x)) ?? 0).map(Math.abs).slice(0, 32); g.dash = arr.some((x) => x > 0) ? arr : []; g.phase = numberOf(doc.resolve(v[1])) ?? 0; } break;
        // CA is the stroking alpha and ca the non-stroking alpha (ISO 32000-2 Table 58)
        case "CA": if (typeof v === "number") g.CA = Math.max(0, Math.min(1, v)); break;
        case "ca": if (typeof v === "number") g.ca = Math.max(0, Math.min(1, v)); break;
        case "BM": {
          // A name, or an array of names of which the first known one applies
          const names = isArray(v) ? v.map((x) => doc.resolve(x)) : [v];
          const hit = names.find((n) => n instanceof PdfName && BLEND_MODES.has(n.name)) as PdfName | undefined;
          g.blend = (hit?.name as BlendMode | undefined) ?? "Normal";
          break;
        }
        case "Font": if (isArray(v)) { const fd = doc.dict(v[0]); if (fd) { g.font = this.fontOf(fd); g.fontSize = numberOf(doc.resolve(v[1])) ?? g.fontSize; } } break;
        // A name (/None) removes the soft mask; a dictionary builds one from its transparency group
        case "SMask": g.smask = v instanceof PdfName ? undefined : this.softMask(dictOf(v)); break;
        default: break;
      }
    }
  }

  /** Builds a soft mask by interpreting its transparency group in the coordinate system current now. */
  private softMask(d: PdfDict | undefined): SoftMask | undefined {
    const doc = this.ctx.doc;
    if (!d || this.formDepth > MAX_FORM_DEPTH) return undefined;
    const group = doc.resolve(d.get("G"));
    if (!(group instanceof PdfStream)) return undefined;
    // /S says whether the group's luminosity or its alpha forms the mask
    const luminosity = doc.name(d, "S") === "Luminosity";
    const sub = new Interpreter(this.ctx, this.gs.ctm, this.budget, this.formDepth + 1);
    try { sub.drawForm(group, this.gs.ctm, this.resources); } catch { this.ctx.doc.warn("object-not-drawn"); return undefined; }
    // Backdrop colour in the group's colour space (default black)
    const bc = doc.array(d, "BC")?.map((x) => numberOf(x) ?? 0);
    const gdict = doc.dict(doc.dict(group.dict)?.get("Group"));
    const cs = parseColorSpace(doc, gdict?.get("CS"), this.resources);
    const backdrop: Rgb = bc && cs && bc.length >= cs.n ? cs.toRgb(bc) : [0, 0, 0];
    return { luminosity, ops: sub.ops, backdrop, bounds: undefined };
  }

  // ---- text ----------------------------------------------------------------------------------------------

  private fontOf(d: PdfDict): PdfFont | undefined {
    // Fonts are cached per font dictionary, failures included, so a broken font is loaded once
    const cache = this.ctx.fontCache;
    if (cache.has(d)) return cache.get(d);
    let f: PdfFont | undefined;
    try { f = loadFont({ doc: this.ctx.doc, fonts: this.ctx.fonts }, d); } catch { this.ctx.doc.warn("font-not-loaded"); }
    cache.set(d, f);
    return f;
  }

  private setFont(a: readonly PdfObj[]): void {
    const name = (a[0] as PdfName | undefined)?.name ?? "";
    // Tf looks the font up in the resources by name; an unknown font leaves later text unshown
    const fd = dictOf(this.lookup("Font", name));
    this.gs.font = fd ? this.fontOf(fd) : undefined;
    this.gs.fontSize = this.num(a, 1);
  }

  private moveText(tx: number, ty: number): void {
    this.tlm = multiply([1, 0, 0, 1, tx, ty], this.tlm);
    this.tm = this.tlm;
  }

  /** `ET`: a text object that used a clipping render mode now clips by the union of its glyphs. */
  private endText(): void {
    if (this.textClip && !this.textClip.empty) this.gs.clip = { path: this.textClip, evenOdd: false, parent: this.gs.clip };
    this.textClip = undefined;
  }

  /** `TJ`: strings show, numbers move the text position by thousandths of the text size. */
  private showArray(o: PdfObj): void {
    if (!isArray(o)) return;
    const g = this.gs;
    // Positive adjustments move left (or up for vertical writing); they scale with the font size, not with spacing
    for (const e of o) {
      if (typeof e === "number") {
        // Vertical writing moves along y and ignores horizontal scaling
        if (g.font?.vertical) this.tm = multiply([1, 0, 0, 1, 0, (-e / 1000) * g.fontSize], this.tm);
        else this.tm = multiply([1, 0, 0, 1, (-e / 1000) * g.fontSize * g.th, 0], this.tm);
      } else this.showText(e);
    }
  }

  /** Shows a string: draws each glyph, records its placement for the text layer, advances the text position. */
  private showText(o: PdfObj): void {
    const font = this.gs.font;
    if (!font || !(o instanceof PdfString)) return;
    const bytes = o.bytes;
    const g = this.gs;
    const fs = g.fontSize;
    const glyphs = font.decode(bytes);
    const mode = g.tmode;
    // Descriptor metrics can be nonsense: clamp them before they size the text boxes
    const ascent = Math.max(0.5, Math.min(1.2, font.ascent / 1000)), descent = Math.max(-0.5, Math.min(0, font.descent / 1000));
    // Per glyph: text rendering matrix, drawing, placement record, then the advance
    for (const gl of glyphs) {
      const trm = multiply([fs * g.th, 0, 0, fs, 0, g.rise], multiply(this.tm, g.ctm));
      // Vertical writing shifts the glyph so its origin sits at the position vector
      const gm = font.vertical && gl.vx !== undefined ? multiply([1, 0, 0, 1, -gl.vx / 1000, -(gl.vy ?? 0) / 1000], trm) : trm;
      if (this.hidden === 0) {
        if (font.type3) this.drawType3(font, gl.code, trm);
        else if (mode !== 3) this.drawGlyph(font, gl, gm, mode);
        if (gl.unicode !== undefined) {
          const w = font.vertical ? 0 : gl.width / 1000;
          const size = Math.hypot(gm[2], gm[3]);
          this.text.add({
            unicode: gl.unicode, x: gm[4], y: gm[5], dx: gm[0] * w, dy: gm[1] * w,
            ux: size > 1e-9 ? gm[2] / size : 0, uy: size > 1e-9 ? gm[3] / size : -1, size, ascent, descent,
          });
        }
      }
      // Advance by the glyph width plus character spacing (and word spacing after a space); vertical text moves down
      if (font.vertical) {
        const ty = ((gl.w1 ?? -1000) / 1000) * fs + g.tc + (gl.isSpace ? g.tw : 0);
        this.tm = multiply([1, 0, 0, 1, 0, ty], this.tm);
      } else {
        const tx = ((gl.width / 1000) * fs + g.tc + (gl.isSpace ? g.tw : 0)) * g.th;
        this.tm = multiply([1, 0, 0, 1, tx, 0], this.tm);
      }
    }
  }

  /** Draws one glyph outline according to the text rendering mode (fill, stroke, both, invisible, and the clip variants). */
  private drawGlyph(font: PdfFont, gl: PdfGlyph, gm: Matrix, mode: number): void {
    const em = font.outline(gl);
    if (!em || em.empty) return;
    // The em-unit outline goes through the text rendering matrix into page space
    const path = em.transform(gm);
    const m = mode % 4;
    if (m === 0 || m === 2) this.fillWith(path, false);
    if (m === 1 || m === 2) this.strokeWith(path);
    // Modes 4–7 add the glyph to the text clip applied at ET
    if (mode >= 4) {
      this.textClip ??= new PdfPath();
      this.textClip.verbs.push(...path.verbs);
      this.textClip.coords.push(...path.coords);
    }
  }

  /** Runs a Type 3 glyph procedure in glyph space. */
  private drawType3(font: PdfFont, code: number, trm: Matrix): void {
    const t3 = font.type3;
    if (!t3 || this.formDepth > 4) return;
    // Glyph procedures are content streams found by code through the encoding's glyph names
    const proc = t3.proc(code);
    if (!proc) return;
    const saved = this.gs, savedStack = this.stack.length, savedIgnore = this.ignoreColor, savedPath = this.path;
    this.gs = { ...saved, ctm: multiply(t3.matrix, trm) };
    this.path = new PdfPath();
    this.formDepth++;
    try {
      // The glyph procedure runs with the font's own resources, falling back to the page's
      this.run(this.ctx.doc.bytes(proc, this.budgetBytes()), t3.resources ?? this.resources);
    } catch { this.ctx.doc.warn("object-not-drawn"); }
    // Restore the state exactly: unbalanced q/Q inside the procedure cannot leak out
    this.formDepth--;
    this.stack.length = savedStack;
    this.gs = saved;
    this.ignoreColor = savedIgnore;
    this.path = savedPath;
  }

  // ---- XObjects, images, marked content ------------------------------------------------------------------

  private doXObject(nameObj: PdfObj): void {
    const name = (nameObj as PdfName | undefined)?.name ?? "";
    const x = this.lookup("XObject", name);
    if (!(x instanceof PdfStream)) return;
    // Optional content: a hidden group hides the object
    if (this.isHiddenOc(x.dict.get("OC"))) return;
    // Only image and form XObjects are drawn (PostScript XObjects are ignored)
    const sub = this.ctx.doc.name(x.dict, "Subtype");
    if (sub === "Image") this.drawImage(x);
    else if (sub === "Form") this.doForm(x);
  }

  /** Draws a form XObject: its matrix, a clip to its bounding box, its own resources. */
  private doForm(form: PdfStream): void {
    const doc = this.ctx.doc;
    if (this.formDepth >= MAX_FORM_DEPTH) { this.stop(); return; }
    // A form is drawn with its own matrix, bounding box and resources, and the state is restored afterwards so it cannot leak
    const d = form.dict;
    const m = doc.array(d, "Matrix")?.map((x) => numberOf(x) ?? 0);
    const fm: Matrix = m && m.length === 6 ? [m[0]!, m[1]!, m[2]!, m[3]!, m[4]!, m[5]!] : IDENTITY;
    const bb = doc.array(d, "BBox")?.map((x) => numberOf(x) ?? 0);
    const saved = this.gs, savedStack = this.stack.length, savedPath = this.path, savedBase = this.patternBase, savedRes = this.resources;
    this.gs = { ...saved, ctm: multiply(fm, saved.ctm) };
    this.path = new PdfPath();
    this.patternBase = this.gs.ctm;
    // The bounding box clips the form
    if (bb && bb.length >= 4) {
      const p = new PdfPath();
      const c = [applyMatrix(this.gs.ctm, bb[0]!, bb[1]!), applyMatrix(this.gs.ctm, bb[2]!, bb[1]!), applyMatrix(this.gs.ctm, bb[2]!, bb[3]!), applyMatrix(this.gs.ctm, bb[0]!, bb[3]!)];
      p.moveTo(c[0]![0], c[0]![1]); p.lineTo(c[1]![0], c[1]![1]); p.lineTo(c[2]![0], c[2]![1]); p.lineTo(c[3]![0], c[3]![1]); p.close();
      this.gs.clip = { path: p, evenOdd: false, parent: this.gs.clip };
    }
    this.formDepth++;
    try {
      // The decoded bytes count against the page's byte budget
      const bytes = doc.bytes(form, this.budgetBytes());
      this.budget.bytes -= bytes.length;
      this.run(bytes, doc.dict(d.get("Resources")) ?? this.resources);
    } catch { doc.warn("object-not-drawn"); }
    // Restore: the form cannot leak graphics-state changes
    this.formDepth--;
    this.stack.length = savedStack;
    this.gs = saved;
    this.path = savedPath;
    this.patternBase = savedBase;
    this.resources = savedRes;
  }

  /** An image XObject placed in the unit square of the current matrix. */
  private drawImage(s: PdfStream): void {
    const doc = this.ctx.doc;
    // Images decode lazily on first paint, so a page that is never rendered never decodes them; the result is kept for later renders
    const res = this.resources;
    const pictures = this.ctx.pictures;
    // Without a picture cache the decoded images are kept here, by reduction (a failed decode is remembered as "no image")
    const local = new Map<number, PdfImage | undefined>();
    // The stream object is the owner of its decoded image in the picture cache (one decode however many pages interpret it)
    const decode = (d: JpegScale): PdfImage | undefined => { try { return decodePdfImage(doc, s, res, 0, d); } catch { doc.warn("image-skipped"); return undefined; } };
    const reducible = this.ctx.reducedJpeg !== false && isReducibleJpeg(doc, s.dict);
    const ref: ImageRef = {
      width: Math.trunc(doc.num(s.dict, "Width") ?? 0), height: Math.trunc(doc.num(s.dict, "Height") ?? 0), reducible,
      get(scaleDenom: JpegScale = 1): PdfImage | undefined {
        // Only a reducible image has copies at other sizes; every other image is one decode, whatever was asked, and a full decode that
        // exists already serves every size
        const d = reducible && !(pictures?.peek(s, "pdf-image") ?? local.get(1)) ? scaleDenom : 1;
        // With a budget the picture cache keeps the image (and remembers a failed decode); without one it is kept here
        if (pictures) return pictures.keep(s, d === 1 ? "pdf-image" : `pdf-image/${d}`, () => decode(d));
        if (!local.has(d)) local.set(d, decode(d));
        return local.get(d);
      },
    };
    this.pushImage(ref, doc.resolve(s.dict.get("Interpolate")) === true);
  }

  private pushImage(ref: ImageRef, interpolate: boolean): void {
    const g = this.gs;
    // A stencil takes the current fill colour; a pattern fill falls back to its stored colour
    this.push({ ...this.base(false), t: "image", image: ref, matrix: g.ctm, color: g.fill.rgb, interpolate });
  }

  /** `BI … ID … EI`: reads the dictionary and the data of an inline image and draws it. */
  private inlineImage(lex: Lexer): void {
    const d = new Map<string, PdfObj>();
    // Key/value pairs up to the ID keyword
    for (let guard = 0; guard < 64 && !lex.atEnd(); guard++) {
      const k = lex.readObject(false);
      if (k instanceof PdfKeyword) { if (k.word === "ID") break; continue; }
      if (!(k instanceof PdfName)) continue;
      d.set(k.name, lex.readObject(false));
    }
    const dict = expandInlineDict(d);
    const data = lex.data;
    // One white-space byte follows ID; the data runs to a plausible EI
    let start = lex.pos;
    if (data[start] === 13 && data[start + 1] === 10) start += 2; else if (data[start] === 10 || data[start] === 13 || data[start] === 32) start += 1;
    const end = this.inlineEnd(data, start, dict);
    lex.pos = Math.min(data.length, end + 2);
    const raw = data.subarray(start, Math.min(end, data.length));
    this.drawImage(new PdfStream(dict, raw, 0, 0));
  }

  /** Where inline image data ends (the offset of `EI`): from the sample size when unfiltered, else by scanning for a plausible `EI`. */
  private inlineEnd(data: Uint8Array, start: number, dict: PdfDict): number {
    const doc = this.ctx.doc;
    // Inline image data has no length field: compute it from the sample layout when it is unfiltered
    const w = Math.trunc(doc.num(dict, "Width") ?? 0), h = Math.trunc(doc.num(dict, "Height") ?? 0);
    const hasFilter = dict.get("Filter") !== undefined;
    if (!hasFilter && w > 0 && h > 0) {
      const mask = doc.resolve(dict.get("ImageMask")) === true;
      const cs = mask ? undefined : parseColorSpace(doc, dict.get("ColorSpace"), this.resources);
      const n = mask ? 1 : cs?.n ?? 1, bpc = mask ? 1 : Math.trunc(doc.num(dict, "BitsPerComponent") ?? 8);
      const len = Math.ceil((w * n * bpc) / 8) * h;
      const at = start + len;
      // Trust the computed length when an EI follows it
      const ei = indexOfBytes(data, "EI", at, at + 16);
      if (ei >= 0) return ei;
    }
    // Scan for white space + "EI" + white space (or end) followed by text that looks like content operators
    let from = start;
    for (let tries = 0; tries < 256; tries++) {
      const ei = indexOfBytes(data, "EI", from);
      if (ei < 0) return data.length;
      const before = ei === start || isWhite(data[ei - 1]!), after = ei + 2 >= data.length || isWhite(data[ei + 2]!);
      if (before && after) {
        // The next bytes must be ordinary text: binary data after "EI" means it was inside the image
        let ok = true;
        for (let k = ei + 2; k < Math.min(data.length, ei + 12); k++) { const c = data[k]!; if (c > 127 || (c < 32 && !isWhite(c))) { ok = false; break; } }
        if (ok) return ei > start && isWhite(data[ei - 1]!) ? ei - 1 : ei;
      }
      from = ei + 2;
    }
    return data.length;
  }

  /** `BDC`: an /OC property list hides its content when the group is off. */
  private beginMarked(a: readonly PdfObj[]): void {
    // BDC with /OC names an optional-content group or membership dictionary that may hide everything up to the matching EMC
    const tag = a[0] instanceof PdfName ? a[0].name : "";
    let hide = false;
    if (tag === "OC") {
      const prop = a[1];
      const ref = prop instanceof PdfName ? this.ctx.doc.dict(this.resources?.get("Properties"))?.get(prop.name) : prop;
      hide = this.isHiddenOc(ref);
    }
    // Every BMC and BDC pushes an entry so each EMC pops in step, hidden or not
    this.marks.push(hide);
    if (hide) this.hidden++;
  }

  /** True when an optional-content group or membership dictionary is off in the default configuration. */
  private isHiddenOc(o: PdfObj): boolean {
    const doc = this.ctx.doc;
    if (o === undefined) return false;
    if (o instanceof PdfRef && this.ctx.hiddenOcgs.has(o.num)) return true;
    const d = doc.dict(o);
    if (!d || doc.name(d, "Type") !== "OCMD") return false;
    // Membership dictionary: the groups' states combined by /P (default AnyOn)
    const raw = d.get("OCGs");
    const list = isArray(doc.resolve(raw)) ? (doc.resolve(raw) as readonly PdfObj[]) : raw === undefined ? [] : [raw];
    if (list.length === 0) return false;
    const offs = list.map((x) => x instanceof PdfRef && this.ctx.hiddenOcgs.has(x.num));
    // The policy /P decides how the group states combine; AnyOn (the default) is visible when any listed group is on
    switch (doc.name(d, "P") ?? "AnyOn") {
      case "AllOn": return offs.some(Boolean);
      case "AnyOff": return !offs.some(Boolean);
      case "AllOff": return !offs.every(Boolean);
      default: return offs.every(Boolean);
    }
  }
}

/** True for PDF white space. */
function isWhite(c: number): boolean {
  return c === 32 || c === 10 || c === 13 || c === 9 || c === 12 || c === 0;
}
