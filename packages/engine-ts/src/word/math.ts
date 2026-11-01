// Word equations (Office Math, OMML, ECMA-376 Part 1 §22.1): m:oMath read into a node tree, laid out as boxes and
// drawn as scene items (text, rules and paths).
// Engine: $WORDCRAFT docx read::math (OMML → MNode), doc::math (node model, math classes), layout::math (box layout of
// fractions, scripts, radicals, n-ary operators, delimiters, functions, limits, accents, bars, boxes, group
// characters, equation arrays, matrices and phantoms). The reference's no-math-font path is what is ported: layout
// constants are fixed fractions of the em (layout::math::state::fallback) and stretched delimiters, radical signs and
// braces are drawn as paths. Not ported: the OpenType MATH table (size variants, glyph assemblies, italic
// corrections), line breaking of long display equations, the linear format, and caret slots (editing only).

import type { TextRun } from "@viewdocs/core";
import type { FontSpec, SceneItem } from "../scene/scene.js";
import { offsetItem } from "../scene/offset.js";
import { attr, kid, kids, textOf, type XNode } from "../package/xml.js";
import type { Inline, Measurer, RunStyle, VectorResult } from "./model.js";

/** A sequence of math nodes (OMML's m:e, m:num, m:sub, …). */
export type Arg = readonly MNode[];

/** One equation node (reference doc::math::MNode). */
export type MNode =
  | { readonly k: "run"; readonly text: string; readonly sty?: "p" | "b" | "i" | "bi"; readonly nor: boolean }
  | { readonly k: "frac"; readonly type: "bar" | "noBar" | "lin" | "skw"; readonly num: Arg; readonly den: Arg }
  | { readonly k: "script"; readonly kind: "sub" | "sup" | "subSup" | "pre"; readonly base: Arg; readonly sub: Arg; readonly sup: Arg }
  | { readonly k: "rad"; readonly deg: Arg; readonly degHide: boolean; readonly e: Arg }
  | { readonly k: "nary"; readonly chr: string; readonly limLoc?: "undOvr" | "subSup"; readonly subHide: boolean; readonly supHide: boolean; readonly sub: Arg; readonly sup: Arg; readonly e: Arg }
  | { readonly k: "delim"; readonly beg: string; readonly end: string; readonly sep: string; readonly elems: readonly Arg[] }
  | { readonly k: "func"; readonly name: Arg; readonly e: Arg }
  | { readonly k: "lim"; readonly upper: boolean; readonly e: Arg; readonly lim: Arg }
  | { readonly k: "acc"; readonly chr: string; readonly e: Arg }
  | { readonly k: "bar"; readonly top: boolean; readonly e: Arg }
  | { readonly k: "box"; readonly border: boolean; readonly hide: readonly [boolean, boolean, boolean, boolean]; readonly strike: readonly [boolean, boolean, boolean, boolean]; readonly e: Arg }
  | { readonly k: "group"; readonly chr: string; readonly top: boolean; readonly e: Arg }
  | { readonly k: "eqArr"; readonly rows: readonly Arg[] }
  | { readonly k: "matrix"; readonly rows: readonly (readonly Arg[])[] }
  | { readonly k: "phant"; readonly show: boolean; readonly zeroW: boolean; readonly zeroA: boolean; readonly zeroD: boolean; readonly e: Arg };

/** Deepest structure nesting read (reference MAX_DEPTH) and most nodes per equation (hostile input). */
const MAX_DEPTH = 64, MAX_NODES = 100_000;

// ---- reading OMML ----

/** An OMML on/off property: present without a value, or with on/1/true, is on. */
function flag(n: XNode | undefined): boolean {
  if (!n) return false;
  const v = attr(n, "val");
  return v === undefined || v === "1" || v === "on" || v === "true";
}

/** A character property (m:chr, m:begChr, …): absent → the default, an empty value → no character. */
function chrOf(pr: XNode | undefined, name: string, d: string): string {
  const n = kid(pr, name);
  if (!n) return d;
  // Only the first character counts (surrogate pairs kept together)
  return [...(attr(n, "val") ?? d)].slice(0, 1).join("");
}

/** Reads the children of an OMML argument element into nodes, within a shared node budget. */
export function readArg(n: XNode | undefined, budget: { n: number } = { n: MAX_NODES }, depth = 0): MNode[] {
  const out: MNode[] = [];
  if (!n || depth > MAX_DEPTH) return out;
  const arg = (name: string, of: XNode = c0): MNode[] => readArg(kid(of, name), budget, depth + 1);
  let c0: XNode = n;
  for (const c of kids(n)) {
    // Every node counts against the budget, so a huge equation stops instead of exhausting memory
    if (--budget.n < 0) break;
    c0 = c;
    switch (c.name) {
      // Runs (math m:r, and Word w:r inside an equation): text plus the math style
      case "r": {
        const rPr = kid(c, "rPr"), sty = attr(kid(rPr, "sty"), "val");
        const text = kids(c, "t").map(textOf).join("").slice(0, 10_000);
        if (text) out.push({ k: "run", text, ...(sty === "p" || sty === "b" || sty === "i" || sty === "bi" ? { sty } : {}), nor: flag(kid(rPr, "nor")) });
        break;
      }
      case "f": {
        const t = attr(kid(kid(c, "fPr"), "type"), "val");
        out.push({ k: "frac", type: t === "noBar" || t === "lin" || t === "skw" ? t : "bar", num: arg("num"), den: arg("den") });
        break;
      }
      case "sSub": out.push({ k: "script", kind: "sub", base: arg("e"), sub: arg("sub"), sup: [] }); break;
      case "sSup": out.push({ k: "script", kind: "sup", base: arg("e"), sub: [], sup: arg("sup") }); break;
      case "sSubSup": out.push({ k: "script", kind: "subSup", base: arg("e"), sub: arg("sub"), sup: arg("sup") }); break;
      case "sPre": out.push({ k: "script", kind: "pre", base: arg("e"), sub: arg("sub"), sup: arg("sup") }); break;
      case "rad": out.push({ k: "rad", deg: arg("deg"), degHide: flag(kid(kid(c, "radPr"), "degHide")), e: arg("e") }); break;
      case "nary": {
        // Defaults: an integral; limits placement from the file (undOvr or subSup), else by the operator
        const pr = kid(c, "naryPr"), loc = attr(kid(pr, "limLoc"), "val");
        out.push({
          k: "nary", chr: chrOf(pr, "chr", "∫"), ...(loc === "undOvr" || loc === "subSup" ? { limLoc: loc } : {}),
          subHide: flag(kid(pr, "subHide")), supHide: flag(kid(pr, "supHide")), sub: arg("sub"), sup: arg("sup"), e: arg("e"),
        });
        break;
      }
      case "d": {
        // Delimiters default to parentheses, the separator to a vertical bar
        const pr = kid(c, "dPr");
        out.push({ k: "delim", beg: chrOf(pr, "begChr", "("), end: chrOf(pr, "endChr", ")"), sep: chrOf(pr, "sepChr", "|"), elems: kids(c, "e").slice(0, 256).map((e) => readArg(e, budget, depth + 1)) });
        break;
      }
      case "func": out.push({ k: "func", name: arg("fName"), e: arg("e") }); break;
      case "limLow": case "limUpp": out.push({ k: "lim", upper: c.name === "limUpp", e: arg("e"), lim: arg("lim") }); break;
      case "acc": out.push({ k: "acc", chr: chrOf(kid(c, "accPr"), "chr", "̂"), e: arg("e") }); break;
      case "bar": out.push({ k: "bar", top: attr(kid(kid(c, "barPr"), "pos"), "val") === "top", e: arg("e") }); break;
      case "borderBox": {
        // Hidden sides (top, bottom, left, right) and strikes (horizontal, vertical, bottom-left↗, top-left↘)
        const pr = kid(c, "borderBoxPr"), f = (name: string): boolean => flag(kid(pr, name));
        out.push({ k: "box", border: true, hide: [f("hideTop"), f("hideBot"), f("hideLeft"), f("hideRight")], strike: [f("strikeH"), f("strikeV"), f("strikeBLTR"), f("strikeTLBR")], e: arg("e") });
        break;
      }
      case "box": out.push({ k: "box", border: false, hide: [true, true, true, true], strike: [false, false, false, false], e: arg("e") }); break;
      case "groupChr": {
        const pr = kid(c, "groupChrPr");
        out.push({ k: "group", chr: chrOf(pr, "chr", "⏟"), top: attr(kid(pr, "pos"), "val") === "top", e: arg("e") });
        break;
      }
      case "eqArr": out.push({ k: "eqArr", rows: kids(c, "e").slice(0, 1000).map((e) => readArg(e, budget, depth + 1)) }); break;
      case "m": out.push({ k: "matrix", rows: kids(c, "mr").slice(0, 1000).map((mr) => kids(mr, "e").slice(0, 256).map((e) => readArg(e, budget, depth + 1))) }); break;
      case "phant": {
        // A phantom is shown unless m:show is off
        const pr = kid(c, "phantPr"), show = kid(pr, "show");
        out.push({ k: "phant", show: show ? flag(show) : true, zeroW: flag(kid(pr, "zeroWid")), zeroA: flag(kid(pr, "zeroAsc")), zeroD: flag(kid(pr, "zeroDesc")), e: arg("e") });
        break;
      }
      // Containers whose content belongs to the equation (inserted text, content controls, nested equations)
      case "oMath": case "ins": case "sdt": case "sdtContent": case "customXml": case "smartTag": out.push(...readArg(c, budget, depth + 1)); break;
      // Property and control elements (m:ctrlPr, m:argPr) and deleted text draw nothing
      default: break;
    }
  }
  return out;
}

/** The plain text of an equation (for the text layer: find and copy). */
export function mathText(arg: Arg): string {
  // Runs in reading order; structures contribute their parts in order
  let s = "";
  const walk = (a: Arg): void => {
    for (const n of a) {
      // The text is capped; each structure lists its parts in reading order
      if (s.length > 100_000) return;
      switch (n.k) {
        case "run": s += n.text; break;
        case "frac": walk(n.num); s += "/"; walk(n.den); break;
        // Pre-scripts are read before their base, other scripts after it
        case "script": if (n.kind === "pre") { walk(n.sub); walk(n.sup); walk(n.base); } else { walk(n.base); walk(n.sub); walk(n.sup); } break;
        case "rad": s += "√"; walk(n.deg); walk(n.e); break;
        case "nary": s += n.chr; walk(n.sub); walk(n.sup); walk(n.e); break;
        case "delim": s += n.beg; n.elems.forEach((e, i) => { if (i) s += n.sep; walk(e); }); s += n.end; break;
        case "func": walk(n.name); s += " "; walk(n.e); break;
        case "lim": walk(n.e); walk(n.lim); break;
        // Rows and cells are separated by spaces; everything else is its base
        case "eqArr": n.rows.forEach((r, i) => { if (i) s += " "; walk(r); }); break;
        case "matrix": n.rows.forEach((r) => r.forEach((e) => { s += " "; walk(e); })); break;
        default: walk(n.e);
      }
    }
  };
  walk(arg);
  // Alignment marks are not text
  return s.replace(/&/g, "");
}

// ---- layout ----

/** Spacing class of an atom (TeX/Word inter-atom spacing). */
type Cls = "ord" | "op" | "bin" | "rel" | "open" | "close" | "punct";

/** A laid-out box: width, extent above and below the baseline (y down), items relative to (0, baseline). */
interface Box { readonly w: number; readonly a: number; readonly d: number; readonly items: readonly SceneItem[]; readonly cls: Cls; readonly marks?: readonly number[] }

/** Layout environment: measurement, font, base size, colour, display style, script level and the node budget. */
interface Env { readonly m: Measurer; readonly family: string; readonly size: number; readonly color: string; readonly display: boolean; readonly level: number; readonly budget: { n: number } }

/** Size factors per script level (text, script, script-script), as in the MATH table's usual percentages. */
const LEVEL_SCALE = [1, 0.7, 0.5] as const;
/** Font size at the environment's level. */
const emOf = (e: Env): number => e.size * (LEVEL_SCALE[e.level] ?? 0.5);
/** One level smaller, never in display style. */
const smaller = (e: Env): Env => ({ ...e, level: Math.min(2, e.level + 1), display: false });

/** Layout constants as fractions of the em (reference layout::math::state::fallback). */
const K = {
  axis: 0.25, accentBase: 0.45, subDown: 0.2, subTopMax: 0.36, supUp: 0.36, supBottomMin: 0.11, supDropMax: 0.25, subSupGap: 0.2, spaceAfterScript: 0.05,
  limGap: 0.1, numUp: 0.39, numUpDisplay: 0.68, denDown: 0.34, denDownDisplay: 0.69, fracGap: 0.04, fracGapDisplay: 0.12, rule: 0.05,
  barGap: 0.15, radGap: 0.05, radGapDisplay: 0.15,
} as const;

/** Binary operators, relations, punctuation, openings and closings (reference doc::math::math_class, reduced). */
const BIN = new Set([..."+−±∓×÷·∗∘∙⊕⊖⊗⊘∪∩∧∨∖⋅"]);
const REL = new Set([..."=<>≤≥≠≈≡≢∼≃≅≆∝→←↔⇒⇐⇔↦∈∉∋⊂⊃⊆⊇⊄⊅≪≫≺≻∣∥⊥:≔≝≜"]);
const PUNCT = new Set([..."," + ";"]);
const OPEN = new Set([..."([{⟨⌊⌈"]), CLOSE = new Set([...")]}⟩⌋⌉!"]);

/** Class of one character. */
function classOf(ch: string): Cls {
  // Operators by table; everything else (letters, digits, symbols) is an ordinary atom
  if (BIN.has(ch)) return "bin";
  if (REL.has(ch)) return "rel";
  if (PUNCT.has(ch)) return "punct";
  if (OPEN.has(ch)) return "open";
  return CLOSE.has(ch) ? "close" : "ord";
}

/** Characters that reach below the baseline (descenders, brackets, commas). */
const DESCENDS = /[gjpqyβγζημξρςφχψ,;()[\]{}|/@Q]/u;

/** A box with no content. */
const EMPTY: Box = { w: 0, a: 0, d: 0, items: [], cls: "ord" };

/** Shifts a box's items. */
const moved = (items: readonly SceneItem[], dx: number, dy: number): SceneItem[] => (dx || dy ? items.map((it) => offsetItem(it, dx, dy)) : [...items]);

/** A text atom in the environment's font: measured width, approximate extents from the em. */
function textBox(e: Env, text: string, italic: boolean, bold: boolean, cls: Cls, size = emOf(e)): Box {
  // Glyph extents are approximated from the em (the Measurer gives advances, not glyph bounds)
  const font: FontSpec = { family: e.family, size, bold, italic };
  const w = e.m.measure(text, font);
  return { w, a: size * 0.72, d: DESCENDS.test(text) ? size * 0.22 : 0, cls, items: [{ type: "text", x: 0, y: 0, text, font, color: e.color, width: w }] };
}

/** Letters drawn in math italic by default (Latin letters and lower-case Greek, as Word does). */
const ITALIC = /^[A-Za-zα-ωϑϕϖϱϵ]$/u;

/** Atoms of one run: letters, digits and operators grouped by class and style; `&` becomes an alignment mark. */
function runBoxes(e: Env, n: Extract<MNode, { k: "run" }>, upright: boolean): Box[] {
  const out: Box[] = [];
  let buf = "", bufItalic = false;
  const bold = n.sty === "b" || n.sty === "bi";
  // Flush the pending ordinary text as one atom
  const flush = (): void => { if (buf) out.push(textBox(e, buf, bufItalic, bold, "ord")); buf = ""; };
  for (const raw of [...n.text].slice(0, 10_000)) {
    // Word shows a hyphen-minus in an equation as a minus sign
    const ch = raw === "-" && !n.nor ? "−" : raw;
    if (ch === "&") { flush(); out.push({ ...EMPTY, marks: [0] }); continue; }
    const cls = n.nor ? "ord" : classOf(ch);
    // Explicit style wins; otherwise letters are italic and the rest upright
    const italic = !upright && !n.nor && (n.sty === "i" || n.sty === "bi" || (n.sty === undefined && ITALIC.test(ch)));
    if (cls !== "ord") { flush(); out.push(textBox(e, ch, false, bold, cls)); continue; }
    if (buf && italic !== bufItalic) flush();
    buf += ch; bufItalic = italic;
  }
  flush();
  return out;
}

/** Space between two atoms in eighteenths of the em (text level only; scripts are set tight). */
function spaceBetween(l: Cls, r: Cls): number {
  // No space inside brackets; relations 5/18, binary operators 4/18, after punctuation and operators 3/18
  if (l === "open" || r === "close" || r === "punct") return 0;
  if (l === "rel" || r === "rel") return l === r ? 0 : 5;
  if (l === "bin" || r === "bin") return 4;
  if (l === "punct") return 3;
  return l === "op" && (r === "ord" || r === "open") ? 3 : 0;
}

/** A horizontal row of boxes with inter-atom spacing; binary operators with nothing to their left become unary. */
function hbox(e: Env, boxes: readonly Box[], cls: Cls = "ord"): Box {
  const items: SceneItem[] = [], marks: number[] = [];
  let x = 0, a = 0, d = 0, prev: Cls | undefined;
  for (const b0 of boxes) {
    // Alignment marks only record their position
    if (b0.marks && !b0.items.length && !b0.w) { marks.push(x); continue; }
    const unary = b0.cls === "bin" && (prev === undefined || prev === "bin" || prev === "rel" || prev === "open" || prev === "punct" || prev === "op");
    const c: Cls = unary ? "ord" : b0.cls;
    // Spacing applies only at text size
    if (prev !== undefined && e.level === 0) x += (spaceBetween(prev, c) / 18) * emOf(e);
    items.push(...moved(b0.items, x, 0));
    x += b0.w; a = Math.max(a, b0.a); d = Math.max(d, b0.d); prev = c;
  }
  return { w: x, a, d, items, cls, ...(marks.length ? { marks } : {}) };
}

/** Lays out an argument as a row. */
function row(e: Env, arg: Arg): Box {
  // Each node becomes a box (runs several), then the row joins them
  const boxes: Box[] = [];
  for (const n of arg) {
    // The node budget bounds the layout work of hostile equations
    if (--e.budget.n < 0) break;
    if (n.k === "run") boxes.push(...runBoxes(e, n, false));
    else boxes.push(node(e, n));
  }
  return hbox(e, boxes);
}

/** A stroked path in the equation colour. */
const stroke = (e: Env, d: string, width: number): SceneItem => ({ type: "path", d, stroke: e.color, strokeWidth: width });
/** A filled rule from (x, y) of size w × h. */
const rule = (e: Env, x: number, y: number, w: number, h: number): SceneItem => ({ type: "rect", x, y, w, h, fill: e.color });
/** Rule thickness at the environment's size (never thinner than 0.4 pt, as in the reference). */
const ruleOf = (e: Env): number => Math.max(0.4, K.rule * emOf(e));

/** Lays out one structure node. */
function node(e: Env, n: Exclude<MNode, { k: "run" }>): Box {
  const em = emOf(e), axis = K.axis * em;
  switch (n.k) {
    case "frac": {
      // Linear and skewed fractions: numerator / denominator on the baseline
      if (n.type === "lin" || n.type === "skw") return hbox(e, [row(e, n.num), textBox(e, "/", false, false, "ord"), row(e, n.den)]);
      // Stacked: display fractions keep the size, inline ones shrink one level
      const ce = e.display ? { ...e, display: false } : smaller(e);
      const num = row(ce, n.num), den = row(ce, n.den), t = ruleOf(e), gap = (e.display ? K.fracGapDisplay : K.fracGap) * em;
      const u = Math.max((e.display ? K.numUpDisplay : K.numUp) * em, axis + t / 2 + gap + num.d);
      const v = Math.max((e.display ? K.denDownDisplay : K.denDown) * em, gap + den.a - axis + t / 2);
      const pad = 0.08 * em, w = Math.max(num.w, den.w) + 2 * pad;
      const items = [...moved(num.items, (w - num.w) / 2, -u), ...moved(den.items, (w - den.w) / 2, v)];
      if (n.type === "bar") items.push(rule(e, 0, -axis - t / 2, w, t));
      return { w, a: u + num.a, d: v + den.d, items, cls: "ord" };
    }
    case "script": {
      // Scripts one level smaller, shifted from the base's extents; sub and sup kept apart by a minimum gap
      const base = row(e, n.base), se = smaller(e);
      const sub = n.kind === "sup" ? EMPTY : row(se, n.sub), sup = n.kind === "sub" ? EMPTY : row(se, n.sup);
      const u = Math.max(K.supUp * em, base.a - K.supDropMax * em, sup.d + K.supBottomMin * em);
      let v = Math.max(K.subDown * em, base.d + 0.05 * em, sub.a - K.subTopMax * em);
      if (n.kind !== "sub" && n.kind !== "sup") {
        const gap = (u - sup.d) - (sub.a - v);
        if (gap < K.subSupGap * em) v += K.subSupGap * em - gap;
      }
      const sw = Math.max(sub.w, sup.w), pre = n.kind === "pre", bx = pre ? sw : 0, sx = pre ? 0 : base.w;
      const items = [...moved(base.items, bx, 0)];
      if (n.kind !== "sub") items.push(...moved(sup.items, sx + (pre ? sw - sup.w : 0), -u));
      if (n.kind !== "sup") items.push(...moved(sub.items, sx + (pre ? sw - sub.w : 0), v));
      return { w: base.w + sw + K.spaceAfterScript * em, a: Math.max(base.a, n.kind === "sub" ? 0 : u + sup.a), d: Math.max(base.d, n.kind === "sup" ? 0 : v + sub.d), items, cls: "ord" };
    }
    case "rad": {
      // The radical sign is a stroked tick plus the overbar above the body
      const body = row(e, n.e), t = ruleOf(e), gap = (e.display ? K.radGapDisplay : K.radGap) * em + t;
      const top = -(body.a + gap + t / 2), bottom = body.d + 0.06 * em, h = bottom - top;
      const ws = 0.56 * em + h * 0.05;
      const deg = n.degHide || !n.deg.length ? undefined : row({ ...e, level: 2, display: false }, n.deg);
      // A degree sits over the tick's left arm; a wide degree pushes the whole radical right
      const kx = deg ? Math.max(0, deg.w - ws * 0.55) : 0;
      const d = `M${kx} ${bottom - h * 0.42} L${kx + ws * 0.22} ${bottom - h * 0.5} L${kx + ws * 0.5} ${bottom} L${kx + ws} ${top} L${kx + ws + body.w + 0.05 * em} ${top}`;
      const items: SceneItem[] = [stroke(e, d, t), ...moved(body.items, kx + ws, 0)];
      if (deg) items.push(...moved(deg.items, kx + ws * 0.55 - deg.w, bottom - h * 0.55));
      const degTop = deg ? -(bottom - h * 0.55) + deg.a : 0;
      return { w: kx + ws + body.w + 0.1 * em, a: Math.max(-top + t / 2, degTop), d: bottom, items, cls: "ord" };
    }
    case "nary": return nary(e, n);
    case "delim": return delim(e, n);
    case "func": {
      // The function name is upright, followed by a thin space and its argument
      const name = hbox(e, n.name.flatMap((x) => (x.k === "run" ? runBoxes(e, x, x.sty === undefined) : [node(e, x)])));
      const arg = row(e, n.e);
      const gap = arg.w ? (3 / 18) * em : 0;
      return { w: name.w + gap + arg.w, a: Math.max(name.a, arg.a), d: Math.max(name.d, arg.d), items: [...name.items, ...moved(arg.items, name.w + gap, 0)], cls: "ord" };
    }
    case "lim": {
      // The limit is set one level smaller, centred under (or over) the base
      const base = row(e, n.e), lim = row(smaller(e), n.lim), w = Math.max(base.w, lim.w), gap = K.limGap * em;
      const y = n.upper ? -(base.a + gap + lim.d) : base.d + gap + lim.a;
      return {
        w, a: n.upper ? -y + lim.a : base.a, d: n.upper ? base.d : y + lim.d,
        items: [...moved(base.items, (w - base.w) / 2, 0), ...moved(lim.items, (w - lim.w) / 2, y)], cls: "op",
      };
    }
    case "acc": return accent(e, n);
    case "bar": {
      // A rule over or under the base with a gap
      const base = row(e, n.e), t = ruleOf(e), gap = K.barGap * em;
      const y = n.top ? -(base.a + gap + t) : base.d + gap;
      return { w: base.w, a: n.top ? base.a + gap + t + 0.05 * em : base.a, d: n.top ? base.d : base.d + gap + t + 0.05 * em, items: [...base.items, rule(e, 0, y, base.w, t)], cls: "ord" };
    }
    case "box": {
      // Border box: the base padded, each unhidden side drawn, and the strike lines
      const base = row(e, n.e);
      if (!n.border) return { ...base, cls: "ord" };
      const pad = 0.1 * em, t = ruleOf(e), w = base.w + 2 * pad, a = base.a + pad, d = base.d + pad;
      const items: SceneItem[] = [...moved(base.items, pad, 0)];
      const line = (x1: number, y1: number, x2: number, y2: number): SceneItem => ({ type: "line", x1, y1, x2, y2, color: e.color, width: t });
      if (!n.hide[0]) items.push(line(0, -a, w, -a));
      if (!n.hide[1]) items.push(line(0, d, w, d));
      if (!n.hide[2]) items.push(line(0, -a, 0, d));
      if (!n.hide[3]) items.push(line(w, -a, w, d));
      if (n.strike[0]) items.push(line(0, -axis, w, -axis));
      if (n.strike[1]) items.push(line(w / 2, -a, w / 2, d));
      if (n.strike[2]) items.push(line(0, d, w, -a));
      if (n.strike[3]) items.push(line(0, -a, w, d));
      return { w, a, d, items, cls: "ord" };
    }
    case "group": return groupChr(e, n);
    case "eqArr": {
      // Rows aligned at their first & (centred when no row has one), stacked and centred on the math axis
      const rows = n.rows.map((r) => row(e, r));
      return stack(e, rows.map((r) => [r]), 0.1 * em, 1.1 * em, 0);
    }
    case "matrix": {
      // Cells centred in their columns, columns 0.8 em apart, rows stacked and centred on the axis
      const rows = n.rows.map((r) => r.map((c) => row(e, c)));
      return stack(e, rows, 0.25 * em, 1.2 * em, 0.8 * em);
    }
    case "phant": {
      // A phantom keeps (or zeroes) the extents of its content and draws it only when shown
      const base = row(e, n.e);
      return { w: n.zeroW ? 0 : base.w, a: n.zeroA ? 0 : base.a, d: n.zeroD ? 0 : base.d, items: n.show ? base.items : [], cls: "ord" };
    }
  }
}

/** Integral signs (they take their limits beside the operator by default). */
const INTEGRALS = new Set([..."∫∬∭∮∯∰∱∲∳⨌"]);

/** An n-ary operator: the enlarged sign centred on the axis, limits above/below or beside it, then the operand. */
function nary(e: Env, n: Extract<MNode, { k: "nary" }>): Box {
  const em = emOf(e), axis = K.axis * em, integral = INTEGRALS.has(n.chr);
  const loc = n.limLoc ?? (integral ? "subSup" : "undOvr");
  // The sign: larger in display style; its middle sits on the math axis
  const size = em * (e.display ? 1.6 : 1.25), op = textBox(e, n.chr, false, false, "op", size);
  const dy = 0.25 * size - axis, oa = 0.75 * size - dy, od = 0.25 * size + dy;
  const se = smaller(e), sub = n.subHide ? EMPTY : row(se, n.sub), sup = n.supHide ? EMPTY : row(se, n.sup);
  const items: SceneItem[] = [];
  let w: number, a = oa, d = od;
  if (loc === "undOvr") {
    // Limits centred over and under the sign
    w = Math.max(op.w, sub.w, sup.w);
    items.push(...moved(op.items, (w - op.w) / 2, dy));
    const gap = K.limGap * em;
    if (sup.w) { const y = -(oa + gap + sup.d); items.push(...moved(sup.items, (w - sup.w) / 2, y)); a = -y + sup.a; }
    if (sub.w) { const y = od + gap + sub.a; items.push(...moved(sub.items, (w - sub.w) / 2, y)); d = y + sub.d; }
  } else {
    // Limits beside the sign, the upper one nudged right for the integral's slant
    items.push(...moved(op.items, 0, dy));
    const supY = -(oa - sup.a * 0.6), subY = od - sub.a * 0.3, slant = integral ? 0.1 * size : 0;
    if (sup.w) { items.push(...moved(sup.items, op.w + slant, supY)); a = Math.max(a, -supY + sup.a); }
    if (sub.w) { items.push(...moved(sub.items, op.w, subY)); d = Math.max(d, subY + sub.d); }
    w = op.w + Math.max(sub.w, sup.w + slant);
  }
  // The operand follows after a thin space
  const body = row(e, n.e), gap = body.w ? (3 / 18) * em : 0;
  items.push(...moved(body.items, w + gap, 0));
  return { w: w + gap + body.w, a: Math.max(a, body.a), d: Math.max(d, body.d), items, cls: "op" };
}

/** Path of a stretched delimiter in a box `dw` wide from `top` to `bottom`; undefined for characters drawn as text. */
function delimPath(ch: string, dw: number, top: number, bottom: number): string | undefined {
  const mid = (top + bottom) / 2, h = bottom - top;
  // Closing shapes mirror the opening ones
  const mirror = ")]}⟩〉⌋⌉".includes(ch);
  const X = (f: number): number => (mirror ? 1 - f : f) * dw;
  switch (ch) {
    case "(": case ")": return `M${X(0.8)} ${top} Q${X(-0.3)} ${mid} ${X(0.8)} ${bottom}`;
    case "[": case "]": return `M${X(0.75)} ${top} L${X(0.3)} ${top} L${X(0.3)} ${bottom} L${X(0.75)} ${bottom}`;
    case "{": case "}": {
      // Two quarter-turns at each end and a cusp in the middle
      const r = Math.min(dw * 0.35, h / 4);
      return `M${X(0.85)} ${top} Q${X(0.45)} ${top} ${X(0.45)} ${top + r} L${X(0.45)} ${mid - r} Q${X(0.45)} ${mid} ${X(0.1)} ${mid} Q${X(0.45)} ${mid} ${X(0.45)} ${mid + r} L${X(0.45)} ${bottom - r} Q${X(0.45)} ${bottom} ${X(0.85)} ${bottom}`;
    }
    case "⟨": case "⟩": case "〈": case "〉": return `M${X(0.8)} ${top} L${X(0.2)} ${mid} L${X(0.8)} ${bottom}`;
    case "⌊": case "⌋": return `M${X(0.3)} ${top} L${X(0.3)} ${bottom} L${X(0.8)} ${bottom}`;
    case "⌈": case "⌉": return `M${X(0.8)} ${top} L${X(0.3)} ${top} L${X(0.3)} ${bottom}`;
    // Bars: one or two vertical lines; anything else is drawn as a text character
    case "|": return `M${dw / 2} ${top} L${dw / 2} ${bottom}`;
    case "‖": return `M${dw * 0.35} ${top} L${dw * 0.35} ${bottom} M${dw * 0.65} ${top} L${dw * 0.65} ${bottom}`;
    default: return undefined;
  }
}

/** Delimiters around elements: text characters at normal height, paths stretched to the content when taller. */
function delim(e: Env, n: Extract<MNode, { k: "delim" }>): Box {
  const em = emOf(e), axis = K.axis * em;
  const elems = n.elems.map((x) => row(e, x));
  const ca = Math.max(0, ...elems.map((b) => b.a)), cd = Math.max(0, ...elems.map((b) => b.d));
  const tall = ca > 0.82 * em || cd > 0.3 * em;
  // The delimiter extent: symmetric about the axis, covering the content
  const half = Math.max(ca - axis, cd + axis, 0.5 * em) + 0.08 * em, top = -axis - half, bottom = -axis + half;
  const dw = Math.max(0.3 * em, 0.33 * em + (bottom - top) * 0.04), t = Math.max(0.5, 0.06 * em);
  /** One delimiter (or separator) as a box. */
  const piece = (ch: string, cls: Cls): Box => {
    if (!ch) return EMPTY;
    const d = tall ? delimPath(ch, dw, top, bottom) : undefined;
    return d ? { w: dw, a: -top, d: bottom, items: [stroke(e, d, t)], cls } : textBox(e, ch, false, false, cls);
  };
  // Elements separated by the separator, with a little room on both sides of it
  const parts: Box[] = [piece(n.beg, "open")];
  elems.forEach((b, i) => {
    if (i) { const s = piece(n.sep, "ord"), pad = 0.1 * em; parts.push({ ...s, w: s.w + 2 * pad, items: moved(s.items, pad, 0) }); }
    parts.push({ ...b, cls: "ord" });
  });
  parts.push(piece(n.end, "close"));
  return hbox(e, parts);
}

/** Combining accents → the spacing characters drawn above the base. */
const SPACING_ACCENT: Readonly<Record<string, string>> = {
  "̀": "`", "́": "´", "̂": "ˆ", "̃": "˜", "̄": "¯", "̆": "˘", "̇": "˙", "̈": "¨", "̊": "˚", "̌": "ˇ",
};

/** An accent over the base: arrows and the overline span the base; other accents are characters centred over it. */
function accent(e: Env, n: Extract<MNode, { k: "acc" }>): Box {
  const em = emOf(e), base = row(e, n.e), t = ruleOf(e);
  const y = -(base.a + 0.12 * em);
  // Wide accents: the overline and the over-arrows (left, right, both)
  if (n.chr === "̅" || n.chr === "⃗" || n.chr === "⃖" || n.chr === "⃡") {
    const w = Math.max(base.w, 0.5 * em), hd = 0.12 * em, items: SceneItem[] = [...moved(base.items, (w - base.w) / 2, 0), { type: "line", x1: 0, y1: y, x2: w, y2: y, color: e.color, width: t }];
    if (n.chr === "⃗" || n.chr === "⃡") items.push(stroke(e, `M${w - hd * 1.5} ${y - hd} L${w} ${y} L${w - hd * 1.5} ${y + hd}`, t));
    if (n.chr === "⃖" || n.chr === "⃡") items.push(stroke(e, `M${hd * 1.5} ${y - hd} L0 ${y} L${hd * 1.5} ${y + hd}`, t));
    return { w, a: -y + hd + t, d: base.d, items, cls: "ord" };
  }
  // Character accents: the spacing form, raised by how far the base reaches above the x-height
  const acc = textBox(e, SPACING_ACCENT[n.chr] ?? n.chr, false, false, "ord");
  const w = Math.max(base.w, acc.w), dy = -Math.max(0, base.a - K.accentBase * em);
  return { w, a: Math.max(base.a, -dy + 0.78 * em), d: base.d, items: [...moved(base.items, (w - base.w) / 2, 0), ...moved(acc.items, (w - acc.w) / 2, dy)], cls: "ord" };
}

/** A group character under or over the base: braces and brackets stretched across it, arrows as lines. */
function groupChr(e: Env, n: Extract<MNode, { k: "group" }>): Box {
  const em = emOf(e), base = row(e, n.e), t = ruleOf(e), gap = 0.1 * em, bh = 0.3 * em, w = base.w;
  // Vertical band of the character: below the base, or above it (mirrored so the brace opens towards the base)
  const y0 = n.top ? -(base.a + gap) : base.d + gap, y1 = n.top ? y0 - bh : y0 + bh, ym = (y0 + y1) / 2, r = Math.min(bh, w / 4);
  let d: string | undefined;
  if (n.chr === "⏟" || n.chr === "⏞") d = `M0 ${y0} Q0 ${ym} ${r} ${ym} L${w / 2 - r} ${ym} Q${w / 2} ${ym} ${w / 2} ${y1} Q${w / 2} ${ym} ${w / 2 + r} ${ym} L${w - r} ${ym} Q${w} ${ym} ${w} ${y0}`;
  else if (n.chr === "⎵" || n.chr === "⎴") d = `M0 ${y0} L0 ${ym} L${w} ${ym} L${w} ${y0}`;
  else if (n.chr === "⏝" || n.chr === "⏜") d = `M0 ${y0} Q${w / 2} ${y1 + (y1 - y0) * 0.5} ${w} ${y0}`;
  else if ("→←↔⇒⇐⇔".includes(n.chr)) {
    // Arrows: a line with heads at the pointing ends
    const hd = 0.12 * em, right = "→↔⇒⇔".includes(n.chr), left = "←↔⇐⇔".includes(n.chr);
    d = `M0 ${ym} L${w} ${ym}${right ? ` M${w - hd * 1.5} ${ym - hd} L${w} ${ym} L${w - hd * 1.5} ${ym + hd}` : ""}${left ? ` M${hd * 1.5} ${ym - hd} L0 ${ym} L${hd * 1.5} ${ym + hd}` : ""}`;
  }
  if (d) return { w, a: n.top ? base.a + gap + bh + t : base.a, d: n.top ? base.d : base.d + gap + bh + t, items: [...base.items, stroke(e, d, t)], cls: "op" };
  // Any other character: drawn as text centred under or over the base
  const c = textBox(e, n.chr, false, false, "ord"), cw = Math.max(w, c.w), cy = n.top ? -(base.a + gap + c.d) : base.d + gap + c.a;
  return { w: cw, a: n.top ? -cy + c.a : base.a, d: n.top ? base.d : cy + c.d, items: [...moved(base.items, (cw - w) / 2, 0), ...moved(c.items, (cw - c.w) / 2, cy)], cls: "op" };
}

/**
 * Rows of cells stacked with a minimum gap and baseline skip, centred as a whole on the math axis. A single column
 * aligns its rows at their first alignment mark (equation arrays), several columns centre each cell (matrices).
 */
function stack(e: Env, rows: readonly (readonly Box[])[], gap: number, skip: number, colGap: number): Box {
  const axis = K.axis * emOf(e), cols = Math.max(0, ...rows.map((r) => r.length));
  if (!rows.length || !cols) return EMPTY;
  // Column widths; for one column with marks, the widths left and right of the alignment point
  const single = cols === 1 && rows.some((r) => r[0]?.marks?.length);
  const leftOf = (b: Box): number => b.marks?.[0] ?? b.w / 2;
  const maxL = single ? Math.max(...rows.map((r) => leftOf(r[0] ?? EMPTY))) : 0;
  const colW = Array.from({ length: cols }, (_, c) => Math.max(0, ...rows.map((r) => r[c]?.w ?? 0)));
  const width = single ? Math.max(...rows.map((r) => maxL - leftOf(r[0] ?? EMPTY) + (r[0]?.w ?? 0))) : colW.reduce((s, w) => s + w, 0) + colGap * (cols - 1);
  // Baselines: each row at least `skip` below the previous one, and `gap` clear of it
  const items: SceneItem[] = [];
  let y = 0, prevD = 0;
  const a0 = Math.max(0, ...(rows[0] ?? []).map((b) => b.a));
  rows.forEach((r, i) => {
    // Row extents decide its baseline below the previous row
    const ra = Math.max(0, ...r.map((b) => b.a)), rd = Math.max(0, ...r.map((b) => b.d));
    if (i) y += Math.max(skip, prevD + gap + ra);
    let x = 0;
    r.forEach((b, c) => {
      // Aligned rows shift so their marks line up; matrix cells centre in their column
      const bx = single ? maxL - leftOf(b) : cols === 1 ? (width - b.w) / 2 : x + ((colW[c] ?? 0) - b.w) / 2;
      items.push(...moved(b.items, bx, y));
      x += (colW[c] ?? 0) + colGap;
    });
    prevD = rd;
  });
  // Centre the block on the axis: its middle moves to −axis
  const top = -a0, bottom = y + prevD, shift = -axis - (top + bottom) / 2;
  return { w: width, a: -(top + shift), d: bottom + shift, items: moved(items, 0, shift), cls: "ord" };
}

// ---- equations as Word inlines ----

/** Font family equations are set in (Word's math font; the font database substitutes it). */
const MATH_FONT = "Cambria Math";

/** Lays out an equation in the paragraph's run style; `display` for equations on their own line. */
export function layoutEquation(arg: Arg, m: Measurer, style: RunStyle, display: boolean): { readonly w: number; readonly a: number; readonly d: number; readonly items: readonly SceneItem[] } {
  // The whole equation shares one node budget for layout
  const e: Env = { m, family: MATH_FONT, size: style.size, color: style.color ?? "#000000", display, level: 0, budget: { n: MAX_NODES } };
  const b = row(e, arg);
  return { w: b.w, a: b.a, d: b.d, items: b.items };
}

/**
 * An m:oMath element as a Word inline: a vector object measured at layout time, standing on the baseline with its
 * descent below it. Display equations (inside m:oMathPara) are aligned on their own line by `display`.
 */
export function equationInline(om: XNode, style: RunStyle, display?: "left" | "center" | "right"): Inline | undefined {
  const arg = readArg(om);
  if (!arg.length) return undefined;
  const text = mathText(arg);
  // Layouts are cached per measurer: measuring (fit) and drawing (draw) use the same one
  const cache = new WeakMap<Measurer, ReturnType<typeof layoutEquation>>();
  const lay = (m: Measurer): ReturnType<typeof layoutEquation> => { let l = cache.get(m); if (!l) { l = layoutEquation(arg, m, style, display !== undefined); cache.set(m, l); } return l; };
  const draw = (m: Measurer): VectorResult => {
    // Items move so the box's top is at y = 0; the text layer gets the equation's plain text across its width
    const l = lay(m), h = l.a + l.d;
    const run: TextRun = { rect: { x: 0, y: 0, w: l.w, h }, text, edgesPt: Array.from({ length: text.length + 1 }, (_, i) => (l.w * i) / Math.max(1, text.length)) };
    return { items: moved(l.items, 0, l.a), runs: text ? [run] : [] };
  };
  return { t: "vector", w: 0, h: 0, draw, fit: (m) => { const l = lay(m); return { w: l.w, h: l.a + l.d, descent: l.d }; }, ...(display ? { display } : {}) };
}
