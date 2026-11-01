// Conditional formatting evaluation (cellIs, text, colorScale, dataBar, top10, aboveAverage, duplicates, blanks).

import type { CellRange, CellView } from "@viewdocs/core";
import { mix } from "../util.js";
import type { Cell, CfRule, SheetModel } from "./model.js";

type CfResult = NonNullable<CellView["cf"]>;

const inRange = (rg: CellRange[], r: number, c: number) => rg.some((x) => r >= x.r0 && r <= x.r1 && c >= x.c0 && c <= x.c1);

interface Stats { nums: number[]; min: number; max: number; avg: number; counts: Map<string, number>; sorted: number[] }

export class CfEvaluator {
  private readonly stats = new Map<CfRule, Stats>();
  constructor(private readonly sheet: SheetModel, private readonly display: (r: number, c: number, cell: Cell) => string) {}

  private statsFor(rule: CfRule): Stats {
    let s = this.stats.get(rule);
    if (s) return s;
    const nums: number[] = [];
    const counts = new Map<string, number>();
    // One pass over the cells that fall inside the rule's ranges collects everything the rule needs (values, counts)
    for (const [r, row] of this.sheet.rows) {
      for (const [c, cell] of row) {
        if (!inRange(rule.ranges, r, c)) continue;
        if (cell.raw.t === "n") nums.push(cell.raw.v);
        if (cell.raw.t !== "blank") { const k = this.display(r, c, cell); counts.set(k, (counts.get(k) ?? 0) + 1); }
      }
    }
    // Sorted values give percentiles and top/bottom-N cut-offs
    const sorted = [...nums].sort((a, b) => a - b);
    s = { nums, sorted, min: sorted[0] ?? 0, max: sorted[sorted.length - 1] ?? 0, avg: nums.length ? nums.reduce((a, b) => a + b, 0) / nums.length : 0, counts };
    this.stats.set(rule, s);
    return s;
  }

  private threshold(cfvo: { type: string; val?: string } | undefined, s: Stats, fallback: number): number {
    if (!cfvo) return fallback;
    // cfvo thresholds: min, max, fixed number, percent of range, or percentile
    const v = cfvo.val === undefined ? NaN : Number(cfvo.val);
    switch (cfvo.type) {
      case "min": return s.min;
      case "max": return s.max;
      case "num": return Number.isFinite(v) ? v : fallback;
      case "percent": return s.min + ((s.max - s.min) * (Number.isFinite(v) ? v : 0)) / 100;
      // Linear interpolation between neighbouring sorted values
      case "percentile": {
        if (!s.sorted.length) return fallback;
        const idx = ((Number.isFinite(v) ? v : 0) / 100) * (s.sorted.length - 1);
        const lo = Math.floor(idx), hi = Math.ceil(idx);
        return s.sorted[lo]! + (s.sorted[hi]! - s.sorted[lo]!) * (idx - lo);
      }
      default: return fallback;
    }
  }

  private constant(f: string | undefined): number | string | undefined {
    if (f === undefined) return undefined;
    const t = f.trim();
    // Formula operands that are quoted strings or plain numbers; cell references are not evaluated (cached values only)
    if (/^".*"$/.test(t)) return t.slice(1, -1).replace(/""/g, '"');
    const n = Number(t);
    return t !== "" && Number.isFinite(n) ? n : undefined;
  }

  evaluate(r: number, c: number, cell: Cell | undefined): CfResult | undefined {
    // Fast path: most sheets have no conditional formatting
    if (this.sheet.cf.length === 0) return undefined;
    let out: CfResult | undefined;
    const raw = cell?.raw ?? { t: "blank" as const };
    // Rules are pre-sorted by priority; earlier rules win for the same style field
    for (const rule of this.sheet.cf) {
      if (rule.kind === "unsupported" || !inRange(rule.ranges, r, c)) continue;
      const hit = this.apply(rule, r, c, cell, raw);
      if (!hit) continue;
      out = out ?? {};
      // Merge: fields already set by a higher-priority rule are kept
      if (hit.styleOverride) out.styleOverride = { ...hit.styleOverride, ...out.styleOverride };
      out.scaleFill ??= hit.scaleFill;
      out.bar ??= hit.bar;
      if (hit.hideValue) out.hideValue = true;
    }
    return out;
  }

  private apply(rule: CfRule, r: number, c: number, cell: Cell | undefined, raw: Cell["raw"]): CfResult | undefined {
    // Rules with a differential style (dxf) override fill/font colour/bold/italic when they match
    const style = rule.dxf ? { styleOverride: rule.dxf } : undefined;
    // Only numeric cells take part in scale, bar, top-N and average rules
    const num = raw.t === "n" ? raw.v : undefined;
    switch (rule.kind) {
      // Compare the cell with one or two constants using the rule's operator
      case "cellIs": {
        const a = this.constant(rule.formulas[0]), b = this.constant(rule.formulas[1]);
        const v: number | string | undefined = raw.t === "n" ? raw.v : raw.t === "s" ? raw.v : undefined;
        if (v === undefined || a === undefined) return undefined;
        // Strings compare case-insensitively; numbers numerically; mixed types never match (NaN)
        const cmpv = (x: number | string, y: number | string) => (typeof x === "string" && typeof y === "string" ? x.toLowerCase().localeCompare(y.toLowerCase()) : typeof x === typeof y ? (x as number) - (y as number) : NaN);
        const d = cmpv(v, a);
        let ok = false;
        switch (rule.operator) {
          case "lessThan": ok = d < 0; break;
          case "lessThanOrEqual": ok = d <= 0; break;
          case "greaterThan": ok = d > 0; break;
          case "greaterThanOrEqual": ok = d >= 0; break;
          case "equal": ok = d === 0; break;
          case "notEqual": ok = d !== 0; break;
          case "between": ok = b !== undefined && d >= 0 && cmpv(v, b) <= 0; break;
          case "notBetween": ok = b !== undefined && (d < 0 || cmpv(v, b) > 0); break;
        }
        return ok ? style : undefined;
      }
      case "text": {
        const t = (rule.text ?? "").toLowerCase();
        if (!t || !cell) return undefined;
        const s = this.display(r, c, cell).toLowerCase();
        const ok = rule.operator === "containsText" ? s.includes(t) : rule.operator === "notContainsText" ? !s.includes(t) : rule.operator === "beginsWith" ? s.startsWith(t) : s.endsWith(t);
        return ok ? style : undefined;
      }
      // Map the value to a position between the 2 or 3 colour stops and interpolate
      case "colorScale": {
        if (num === undefined || !rule.colors || rule.colors.length < 2) return undefined;
        const s = this.statsFor(rule);
        const cv = rule.cfvo ?? [];
        const stops = rule.colors.length === 3 ? [0, 1, 2] : [0, 1];
        const th = stops.map((i) => this.threshold(cv[i], s, i === 0 ? s.min : s.max));
        const cols = rule.colors;
        // Clamp into the scale so out-of-range values take the end colours
        const x = Math.min(Math.max(num, th[0]!), th[th.length - 1]!);
        if (th.length === 2) {
          const t = th[1]! === th[0]! ? 0 : (x - th[0]!) / (th[1]! - th[0]!);
          return { scaleFill: mix(cols[0]!, cols[1]!, t) };
        }
        if (x <= th[1]!) return { scaleFill: mix(cols[0]!, cols[1]!, th[1]! === th[0]! ? 1 : (x - th[0]!) / (th[1]! - th[0]!)) };
        return { scaleFill: mix(cols[1]!, cols[2]!, th[2]! === th[1]! ? 1 : (x - th[1]!) / (th[2]! - th[1]!)) };
      }
      // Bar length = (value - lower) / (upper - lower), clamped to 0..1
      case "dataBar": {
        if (num === undefined) return undefined;
        const s = this.statsFor(rule);
        const lo = this.threshold(rule.cfvo?.[0], s, s.min), hi = this.threshold(rule.cfvo?.[1], s, s.max);
        const frac = hi === lo ? 1 : Math.min(1, Math.max(0, (num - lo) / (hi - lo)));
        return { bar: { frac, color: rule.barColor ?? "#638ec6", gradient: true }, hideValue: !rule.showValue };
      }
      // Cut-off = the Nth largest (or smallest) value; percent mode converts the rank to a count first
      case "top10": {
        if (num === undefined) return undefined;
        const s = this.statsFor(rule);
        const n = rule.percent ? Math.max(1, Math.floor((s.sorted.length * (rule.rank ?? 10)) / 100)) : (rule.rank ?? 10);
        const cutoff = rule.bottom ? s.sorted[Math.min(n, s.sorted.length) - 1] : s.sorted[Math.max(s.sorted.length - n, 0)];
        if (cutoff === undefined) return undefined;
        return (rule.bottom ? num <= cutoff : num >= cutoff) ? style : undefined;
      }
      // Compare against the mean of the numeric cells in the range
      case "aboveAverage": {
        if (num === undefined) return undefined;
        const s = this.statsFor(rule);
        return (rule.below ? num < s.avg : num > s.avg) ? style : undefined;
      }
      // Count identical display strings in the range; duplicates > 1, uniques == 1
      case "duplicates": case "uniques": {
        if (!cell || raw.t === "blank") return undefined;
        const count = this.statsFor(rule).counts.get(this.display(r, c, cell)) ?? 0;
        return (rule.kind === "duplicates" ? count > 1 : count === 1) ? style : undefined;
      }
      // Simple state rules: blank, non-blank, error
      case "blanks": return raw.t === "blank" ? style : undefined;
      case "notBlanks": return raw.t !== "blank" ? style : undefined;
      case "errors": return raw.t === "e" ? style : undefined;
      default: return undefined;
    }
  }
}
