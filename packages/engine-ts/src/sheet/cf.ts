// Conditional formatting evaluation (GridCraft engine/cf.rs `CfCache::look`): cell value, text, colour scales,
// data bars, icon sets, top/bottom, average, duplicates, blanks/errors and formula expressions.

import type { CfLook } from "@viewdocs/core";
import { mix } from "../color.js";
import { parseFormula, shiftNode, type Node } from "./formula/ast.js";
import { evaluateAt, rawToScalar, truthy, type EvalCtx } from "./formula/eval.js";
import { FUNCTIONS } from "./formula/functions.js";
import type { Cell, CfRule, Rng, SheetModel, WorkbookModel } from "./model.js";

/** True when (r, c) lies in any of the ranges. */
const inRange = (rg: readonly Rng[], r: number, c: number): boolean => rg.some((x) => r >= x.r0 && r <= x.r1 && c >= x.c0 && c <= x.c1);

/** Per-rule statistics over its ranges, computed once and cached. */
interface Stats { readonly sorted: readonly number[]; readonly min: number; readonly max: number; readonly avg: number; readonly counts: ReadonlyMap<string, number> }

/** Number of icons per icon-set name prefix. */
const iconCount = (set: string): number => (set.startsWith("5") ? 5 : set.startsWith("4") ? 4 : 3);

type MutableLook = { -readonly [K in keyof CfLook]: CfLook[K] };

/** Evaluates conditional formats for one sheet; caches statistics and parsed expressions per rule. */
export class CfEvaluator {
  private readonly stats = new Map<CfRule, Stats>();
  private readonly asts = new Map<CfRule, Node | undefined>();

  constructor(private readonly wb: WorkbookModel, private readonly sheet: SheetModel, private readonly display: (cell: Cell) => string) {}

  /** One pass over the cells of the rule's ranges: sorted numbers, average, and text counts for duplicates. */
  private statsFor(rule: CfRule): Stats {
    // Per-rule statistics over the rule's ranges are computed once and cached
    let s = this.stats.get(rule);
    if (s) return s;
    const nums: number[] = [];
    const counts = new Map<string, number>();
    // Collect numbers, and display-text counts for duplicate/unique rules
    for (const [r, row] of this.sheet.rows) for (const [c, cell] of row) {
      if (!inRange(rule.ranges, r, c)) continue;
      if (cell.raw.t === "n") nums.push(cell.raw.v);
      if (cell.raw.t !== "blank") { const k = this.display(cell).toLowerCase(); counts.set(k, (counts.get(k) ?? 0) + 1); }
    }
    const sorted = [...nums].sort((a, b) => a - b);
    s = { sorted, min: sorted[0] ?? 0, max: sorted[sorted.length - 1] ?? 0, avg: nums.length ? nums.reduce((a, b) => a + b, 0) / nums.length : 0, counts };
    this.stats.set(rule, s);
    return s;
  }

  /** Threshold value of a cfvo (min, max, num, percent, percentile; formulas fall back). */
  private threshold(cfvo: { readonly type: string; readonly val?: string } | undefined, s: Stats, fallback: number): number {
    // No threshold definition: use the fallback (min or max)
    if (!cfvo) return fallback;
    const v = cfvo.val === undefined ? NaN : Number(cfvo.val);
    switch (cfvo.type) {
      case "min": return s.min;
      case "max": return s.max;
      case "num": return Number.isFinite(v) ? v : fallback;
      case "percent": return s.min + ((s.max - s.min) * (Number.isFinite(v) ? v : 0)) / 100;
      case "percentile": {
        if (!s.sorted.length) return fallback;
        // Linear interpolation between neighbouring sorted values
        const idx = ((Number.isFinite(v) ? v : 0) / 100) * (s.sorted.length - 1);
        const lo = Math.floor(idx), hi = Math.ceil(idx);
        return s.sorted[lo]! + (s.sorted[hi]! - s.sorted[lo]!) * (idx - lo);
      }
      default: return fallback;
    }
  }

  /** Formula operand: a constant, or an expression evaluated relative to the cell (cached values only). */
  private operand(f: string | undefined, r: number, c: number, rule: CfRule): number | string | undefined {
    if (f === undefined) return undefined;
    const t = f.trim();
    if (/^".*"$/.test(t)) return t.slice(1, -1).replace(/""/g, '"');
    if (t !== "" && Number.isFinite(Number(t))) return Number(t);
    // Anything else is a formula, e.g. =$B$1 or =AVERAGE(...)
    const v = this.evalExpr(t, r, c, rule);
    return typeof v === "number" || typeof v === "string" ? v : undefined;
  }

  /** Evaluates a rule formula at a cell: relative references move with the cell from the range's top-left. */
  private evalExpr(text: string, r: number, c: number, rule: CfRule): unknown {
    // Expressions are parsed once per rule; a parse failure disables the rule
    let ast = this.asts.get(rule);
    if (!this.asts.has(rule)) { try { ast = parseFormula(text); } catch { ast = undefined; } this.asts.set(rule, ast); }
    if (!ast) return undefined;
    // Relative references move with the cell, measured from the top-left of the first range
    const top = rule.ranges[0];
    const node = top ? shiftNode(ast, r - top.r0, c - top.c0) : ast;
    const ctx: EvalCtx = {
      wb: this.wb, sheet: this.sheet.name, row: r, col: c, now: () => 0, fns: FUNCTIONS,
      cell: (s, rr, cc) => { const m = this.wb.sheets.find((x) => x.model.name.toLowerCase() === s.toLowerCase())?.model; const cell = m?.rows.get(rr)?.get(cc); return cell ? rawToScalar(cell.raw) : undefined; },
    };
    return evaluateAt(node, ctx);
  }

  /** The combined look of every matching rule; earlier (higher-priority) rules win per field. */
  evaluate(r: number, c: number, cell: Cell | undefined): CfLook | undefined {
    // Fast path: most sheets have no conditional formatting
    // Rules apply in priority order; the first rule to set a property wins
    if (this.sheet.cf.length === 0) return undefined;
    let out: MutableLook | undefined;
    for (const rule of this.sheet.cf) {
      if (rule.kind === "unsupported" || !inRange(rule.ranges, r, c)) continue;
      const hit = this.apply(rule, r, c, cell);
      if (!hit) continue;
      out ??= {};
      for (const [k, v] of Object.entries(hit) as [keyof CfLook, never][]) if (out[k] === undefined && v !== undefined) out[k] = v;
    }
    return out;
  }

  /** One rule at one cell. */
  private apply(rule: CfRule, r: number, c: number, cell: Cell | undefined): CfLook | undefined {
    // Blank when the cell has no value
    const raw = cell?.raw ?? { t: "blank" as const };
    // Rules with a differential style (dxf) override fill/font colour/bold/italic when they match
    const style: CfLook | undefined = rule.dxf ? { ...(rule.dxf.fill ? { fill: rule.dxf.fill } : {}), ...(rule.dxf.color ? { fontColor: rule.dxf.color } : {}), ...(rule.dxf.bold !== undefined ? { bold: rule.dxf.bold } : {}), ...(rule.dxf.italic !== undefined ? { italic: rule.dxf.italic } : {}) } : undefined;
    // Numeric value for scale, bar, icon and ranking rules; hideValue when the rule says so
    const num = raw.t === "n" ? raw.v : undefined;
    const hide = rule.showValue ? {} : { hideValue: true };
    switch (rule.kind) {
      case "cellIs": {
        // cellIs: compare with one or two operands (text compares case-insensitively)
        const a = this.operand(rule.formulas[0], r, c, rule), b = this.operand(rule.formulas[1], r, c, rule);
        const v: number | string | undefined = raw.t === "n" || raw.t === "s" ? raw.v : undefined;
        if (v === undefined || a === undefined) return undefined;
        // Strings compare case-insensitively; mixed types never match
        const cmp = (x: number | string, y: number | string): number => (typeof x === "string" && typeof y === "string" ? x.toLowerCase().localeCompare(y.toLowerCase()) : typeof x === typeof y ? (x as number) - (y as number) : NaN);
        const d = cmp(v, a);
        const ok = rule.operator === "lessThan" ? d < 0 : rule.operator === "lessThanOrEqual" ? d <= 0 : rule.operator === "greaterThan" ? d > 0 : rule.operator === "greaterThanOrEqual" ? d >= 0 : rule.operator === "notEqual" ? d !== 0
          : rule.operator === "between" ? b !== undefined && d >= 0 && cmp(v, b) <= 0 : rule.operator === "notBetween" ? b !== undefined && (d < 0 || cmp(v, b) > 0) : d === 0;
        return ok ? style : undefined;
      }
      case "text": {
        // text: contains / does not contain / begins / ends, case-insensitive
        const t = (rule.text ?? "").toLowerCase();
        if (!t || !cell) return undefined;
        const s = this.display(cell).toLowerCase();
        const ok = rule.operator === "containsText" ? s.includes(t) : rule.operator === "notContainsText" ? !s.includes(t) : rule.operator === "beginsWith" ? s.startsWith(t) : s.endsWith(t);
        return ok ? style : undefined;
      }
      case "colorScale": {
        if (num === undefined || !rule.colors || rule.colors.length < 2) return undefined;
        // Position of the value between the 2 or 3 stops, interpolated colour
        const s = this.statsFor(rule), cv = rule.cfvo ?? [], cols = rule.colors;
        // colorScale: two or three thresholds; the value is clamped, then colours are mixed per segment
        const th = (cols.length === 3 ? [0, 1, 2] : [0, 1]).map((i) => this.threshold(cv[i], s, i === 0 ? s.min : s.max));
        const x = Math.min(Math.max(num, th[0]!), th[th.length - 1]!);
        const seg = (a: number, b: number, ca: string, cb: string): string => mix(ca, cb, b === a ? 1 : (x - a) / (b - a));
        if (th.length === 2) return { scaleFill: seg(th[0]!, th[1]!, cols[0]!, cols[1]!) };
        return { scaleFill: x <= th[1]! ? seg(th[0]!, th[1]!, cols[0]!, cols[1]!) : seg(th[1]!, th[2]!, cols[1]!, cols[2]!) };
      }
      case "dataBar": {
        if (num === undefined) return undefined;
        // dataBar: fraction of the bar between the low and high thresholds
        const s = this.statsFor(rule);
        const lo = this.threshold(rule.cfvo?.[0], s, s.min), hi = this.threshold(rule.cfvo?.[1], s, s.max);
        // Bar length = position of the value between the thresholds
        const frac = hi === lo ? 1 : Math.min(1, Math.max(0, (num - lo) / (hi - lo)));
        return { bar: { frac, color: rule.barColor ?? "#638ec6", gradient: true }, ...hide };
      }
      case "iconSet": {
        if (num === undefined) return undefined;
        const s = this.statsFor(rule), n = iconCount(rule.iconSet ?? "3TrafficLights1");
        // The icon is the highest threshold the value reaches (thresholds default to percent 0/33/67 …)
        let idx = 0;
        // iconSet: the icon index is the highest threshold the value reaches
        for (let k = 1; k < n; k++) {
          const cv = rule.cfvo?.[k] ?? { type: "percent", val: String(Math.round((k * 100) / n)) };
          const t = this.threshold(cv, s, s.min);
          if ("gte" in cv && cv.gte === false ? num > t : num >= t) idx = k;
        }
        return { icon: { set: rule.iconSet ?? "3TrafficLights1", index: rule.reverse ? n - 1 - idx : idx }, ...hide };
      }
      case "top10": {
        if (num === undefined) return undefined;
        // top10: by rank or percent, from the top or the bottom
        const s = this.statsFor(rule);
        const n = rule.percent ? Math.max(1, Math.floor((s.sorted.length * (rule.rank ?? 10)) / 100)) : rule.rank ?? 10;
        const cutoff = rule.bottom ? s.sorted[Math.min(n, s.sorted.length) - 1] : s.sorted[Math.max(s.sorted.length - n, 0)];
        if (cutoff === undefined) return undefined;
        return (rule.bottom ? num <= cutoff : num >= cutoff) ? style : undefined;
      }
      case "aboveAverage": {
        if (num === undefined) return undefined;
        // aboveAverage, duplicates/uniques, blanks, errors and expression rules
        const s = this.statsFor(rule);
        return (rule.below ? num < s.avg : num > s.avg) ? style : undefined;
      }
      case "duplicates": case "uniques": {
        if (!cell || raw.t === "blank") return undefined;
        const count = this.statsFor(rule).counts.get(this.display(cell).toLowerCase()) ?? 0;
        return (rule.kind === "duplicates" ? count > 1 : count === 1) ? style : undefined;
      }
      case "blanks": return raw.t === "blank" || (raw.t === "s" && raw.v.trim() === "") ? style : undefined;
      case "notBlanks": return raw.t !== "blank" ? style : undefined;
      case "errors": return raw.t === "e" ? style : undefined;
      case "noErrors": return raw.t !== "e" ? style : undefined;
      case "expression": return truthy(this.evalExpr(rule.formulas[0] ?? "", r, c, rule) as never) ? style : undefined;
      default: return undefined;
    }
  }
}

/** Raw → scalar helper re-exported for the handle. */
export { rawToScalar };
