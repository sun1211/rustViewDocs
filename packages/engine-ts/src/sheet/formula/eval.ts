// Formula evaluator and on-request recalculation (GridCraft `calc`: evaluate with cached values, recalc_all).
// Recalc is off by default (convention §11.4); it runs only when the user asks, under a deadline.

import { parseA1 } from "@viewdocs/core";
import type { Raw, WorkbookModel } from "../model.js";
import { parseFormula, type Node } from "./ast.js";
import { ErrSignal, FErr, NAME, REF, VALUE, isMatrix, isRange, toBool, toNum, toStr, type Matrix, type RangeVal, type Scalar, type Value } from "./value.js";

/** Evaluation context: where the formula sits and how to read other cells. */
export interface EvalCtx {
  readonly wb: WorkbookModel;
  readonly sheet: string;
  readonly row: number;
  readonly col: number;
  /** Reads a cell value (recalculating formulas on demand during recalc). */
  readonly cell: (sheet: string, r: number, c: number) => Scalar;
  readonly now: () => number;
  /** Function library (injected so the evaluator and the library do not import each other). */
  readonly fns: Readonly<Record<string, (args: readonly Node[], ctx: EvalCtx) => Value>>;
}

/** Converts a stored raw value to a scalar. */
export function rawToScalar(raw: Raw): Scalar {
  // Stored values map directly; error codes become FErr, blanks undefined
  switch (raw.t) {
    case "n": case "s": case "b": return raw.v;
    case "e": return new FErr(raw.v);
    default: return undefined;
  }
}

/** The sheet model by name (case-insensitive). */
function sheetOf(wb: WorkbookModel, name: string): WorkbookModel["sheets"][number]["model"] | undefined {
  const lower = name.toLowerCase();
  return wb.sheets.find((s) => s.model.name.toLowerCase() === lower)?.model;
}

/** Clamps whole-column/row ranges to the sheet's used area so iteration stays bounded. */
export function clampRange(wb: WorkbookModel, r: RangeVal): RangeVal {
  const s = sheetOf(wb, r.sheet);
  if (!s) return r;
  return { ...r, r1: Math.min(r.r1, Math.max(r.r0, s.maxRow)), c1: Math.min(r.c1, Math.max(r.c0, s.maxCol)) };
}

/** Every scalar of a value, row by row (ranges read their cells, matrices their items). */
export function cells(ctx: EvalCtx, v: Value): Scalar[][] {
  // A range is clamped to the used area and read row by row
  if (isRange(v)) {
    const r = clampRange(ctx.wb, v);
    const out: Scalar[][] = [];
    // Bounded by the used area; a hostile 1M×16K reference over an empty sheet stays tiny
    for (let row = r.r0; row <= r.r1; row++) { const line: Scalar[] = []; for (let c = r.c0; c <= r.c1; c++) line.push(ctx.cell(r.sheet, row, c)); out.push(line); }
    return out;
  }
  if (isMatrix(v)) return v.rows.map((r) => [...r]);
  return [[v]];
}

/** A value reduced to one scalar (top-left of ranges/matrices; implicit intersection is not modelled). */
export function scalar(ctx: EvalCtx, v: Value): Scalar {
  if (isRange(v)) {
    // A single-row or single-column range intersects the formula's own row/column
    if (v.r0 === v.r1) return ctx.cell(v.sheet, v.r0, v.c0 === v.c1 ? v.c0 : Math.min(Math.max(ctx.col, v.c0), v.c1));
    if (v.c0 === v.c1) return ctx.cell(v.sheet, Math.min(Math.max(ctx.row, v.r0), v.r1), v.c0);
    return VALUE;
  }
  // Arrays use their top-left element
  if (isMatrix(v)) return v.rows[0]?.[0];
  return v;
}

/** Applies a scalar operation element-wise when either side is an array (array formulas such as SUMPRODUCT(...)). */
function broadcast(ctx: EvalCtx, a: Value, b: Value, f: (x: Scalar, y: Scalar) => Scalar): Value {
  // Plain scalars skip the matrix path
  if (!isRange(a) && !isMatrix(a) && !isRange(b) && !isMatrix(b)) return f(a, b);
  const A = cells(ctx, a), B = cells(ctx, b);
  const rows = Math.max(A.length, B.length), cols = Math.max(A[0]?.length ?? 0, B[0]?.length ?? 0);
  const at = (m: Scalar[][], r: number, c: number): Scalar => (m.length === 1 ? m[0] : m[r])?.[(m[0]?.length ?? 0) === 1 ? 0 : c];
  // Result has the larger shape; a single row or column stretches, and each element's error is caught
  const out: Scalar[][] = [];
  for (let r = 0; r < rows; r++) { const line: Scalar[] = []; for (let c = 0; c < cols; c++) line.push(guard(() => f(at(A, r, c), at(B, r, c)))); out.push(line); }
  return { k: "matrix", rows: out } as Matrix;
}

/** Runs `f`, turning error signals into error values. */
export function guard(f: () => Scalar): Scalar {
  try { return f(); } catch (e) { if (e instanceof ErrSignal) return e.err; throw e; }
}

/** Compares two scalars Excel-style: numbers < text < booleans; text is case-insensitive. */
export function compare(x: Scalar, y: Scalar): number {
  const rank = (v: Scalar): number => (typeof v === "number" || v === undefined ? 0 : typeof v === "string" ? 1 : 2);
  // Blank compares as 0 or "" depending on the other side
  if (x === undefined) x = typeof y === "string" ? "" : typeof y === "boolean" ? false : 0;
  if (y === undefined) y = typeof x === "string" ? "" : typeof x === "boolean" ? false : 0;
  // Numbers sort before text, text before booleans (Excel ordering)
  if (rank(x) !== rank(y)) return rank(x) - rank(y);
  if (typeof x === "string" && typeof y === "string") return x.toLowerCase() < y.toLowerCase() ? -1 : x.toLowerCase() > y.toLowerCase() ? 1 : 0;
  const a = Number(x), b = Number(y);
  return a < b ? -1 : a > b ? 1 : 0;
}

/** Binary operator on scalars. */
function binop(op: string, x: Scalar, y: Scalar): Scalar {
  // Errors propagate from the left operand first
  // Errors on either side win, left first
  if (x instanceof FErr) return x;
  if (y instanceof FErr) return y;
  // Arithmetic coerces to numbers; comparisons use Excel ordering
  switch (op) {
    case "+": return toNum(x) + toNum(y);
    case "-": return toNum(x) - toNum(y);
    case "*": return toNum(x) * toNum(y);
    case "/": { const d = toNum(y); return d === 0 ? new FErr("#DIV/0!") : toNum(x) / d; }
    case "^": { const r = Math.pow(toNum(x), toNum(y)); return Number.isFinite(r) ? r : new FErr("#NUM!"); }
    case "&": return toStr(x) + toStr(y);
    case "=": return compare(x, y) === 0;
    case "<>": return compare(x, y) !== 0;
    case "<": return compare(x, y) < 0;
    case ">": return compare(x, y) > 0;
    case "<=": return compare(x, y) <= 0;
    case ">=": return compare(x, y) >= 0;
    default: return VALUE;
  }
}

/** Evaluates an AST node. */
export function evaluate(n: Node, ctx: EvalCtx): Value {
  try {
    // Dispatch by node kind; literals return their value
    switch (n.k) {
      case "num": case "str": case "bool": return n.v;
      case "err": return new FErr(n.v);
      case "missing": return undefined;
      case "ref": {
        // Out-of-grid references (after shifting) are #REF!
        if (n.r < 0 || n.c < 0 || n.r >= 1_048_576 || n.c >= 16_384) return REF;
        const sheet = n.sheet ?? ctx.sheet;
        if (!sheetOf(ctx.wb, sheet)) return REF;
        return ctx.cell(sheet, n.r, n.c);
      }
      // Ranges stay references so functions can read or intersect them
      case "range": {
        if (n.r0 < 0 || n.c0 < 0) return REF;
        const sheet = n.sheet ?? ctx.sheet;
        if (!sheetOf(ctx.wb, sheet)) return REF;
        return { k: "range", sheet, r0: n.r0, c0: n.c0, r1: n.r1, c1: n.c1 };
      }
      case "name": return evalName(n.name, ctx);
      // Operators broadcast element-wise over arrays and ranges
      case "un": { const v = evaluate(n.a, ctx); return broadcast(ctx, v, 0, (x) => (x instanceof FErr ? x : n.op === "-" ? -toNum(x) : toNum(x))); }
      case "pct": { const v = evaluate(n.a, ctx); return broadcast(ctx, v, 0, (x) => (x instanceof FErr ? x : toNum(x) / 100)); }
      case "bin": return broadcast(ctx, evaluate(n.a, ctx), evaluate(n.b, ctx), (x, y) => binop(n.op, x, y));
      case "arr": return { k: "matrix", rows: n.rows.map((r) => r.map((e) => scalar(ctx, evaluate(e, ctx)))) };
      case "call": {
        const f = ctx.fns[n.name];
        // Unknown functions are #NAME? like Excel
        if (!f) return NAME;
        return f(n.args, ctx);
      }
    }
  } catch (e) {
    if (e instanceof ErrSignal) return e.err;
    throw e;
  }
}

/** Defined name → value (sheet-scoped names first). */
function evalName(name: string, ctx: EvalCtx): Value {
  const def = ctx.wb.names.get(`${ctx.sheet}!${name}`.toLowerCase()) ?? ctx.wb.names.get(name.toLowerCase());
  if (def === undefined) return NAME;
  try { return evaluate(parseFormula(def), ctx); } catch { return NAME; }
}

/** Evaluates formula text to a scalar at a position (used by conditional formatting expressions). */
export function evaluateAt(ast: Node, ctx: EvalCtx): Scalar {
  return scalar(ctx, evaluate(ast, ctx));
}

/** Truthiness of a CF expression result. */
export function truthy(v: Scalar): boolean {
  try { return !(v instanceof FErr) && toBool(v); } catch { return false; }
}

/** Reference text "Sheet1!$A$1" → { sheet, row, col } (for INDIRECT and names). */
export function parseRefText(text: string, sheet: string): { sheet: string; row: number; col: number } | undefined {
  // Optional sheet prefix before the last "!" (quotes stripped), then the A1 address
  const bang = text.lastIndexOf("!");
  const s = bang >= 0 ? text.slice(0, bang).replace(/^'(.*)'$/, "$1") : sheet;
  const a = parseA1(text.slice(bang + 1).replace(/\$/g, ""));
  return a ? { sheet: s, row: a.row, col: a.col } : undefined;
}

export { toBool, toNum, toStr };
