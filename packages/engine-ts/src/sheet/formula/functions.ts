// Worksheet function library for on-request recalculation (GridCraft `functions`, 513 functions upstream; this is the
// common subset: math, statistics, logic, text, lookup, information, date/time, financial).

import { formatValue } from "../numfmt.js";
import type { Node } from "./ast.js";
import { serialToYmd, weekday, ymdToSerial } from "./dates.js";
import { cells, clampRange, compare, evaluate, guard, parseRefText, scalar, type EvalCtx } from "./eval.js";
import { DIV0, ErrSignal, FErr, NA, NUM, REF, VALUE, isMatrix, isRange, toBool, toNum, toStr, type Matrix, type Scalar, type Value } from "./value.js";

/** A worksheet function: lazy arguments (IF/IFERROR evaluate only what they need). */
export type Fn = (args: readonly Node[], ctx: EvalCtx) => Value;

/** Throws the error when a scalar is an error (propagation). */
function check(v: Scalar): Scalar { if (v instanceof FErr) throw new ErrSignal(v); return v; }
/** Evaluates argument i to a scalar. */
const S = (a: readonly Node[], i: number, ctx: EvalCtx): Scalar => (a[i] ? scalar(ctx, evaluate(a[i]!, ctx)) : undefined);
const N = (a: readonly Node[], i: number, ctx: EvalCtx, d?: number): number => (a[i] === undefined || a[i]!.k === "missing" ? (d === undefined ? toNum(undefined) : d) : toNum(check(S(a, i, ctx))));
const T = (a: readonly Node[], i: number, ctx: EvalCtx, d = ""): string => (a[i] === undefined || a[i]!.k === "missing" ? d : toStr(check(S(a, i, ctx))));
const B = (a: readonly Node[], i: number, ctx: EvalCtx, d = false): boolean => (a[i] === undefined || a[i]!.k === "missing" ? d : toBool(check(S(a, i, ctx))));
/** Evaluates argument i to a 2-D grid of scalars. */
const G = (a: readonly Node[], i: number, ctx: EvalCtx): Scalar[][] => (a[i] ? cells(ctx, evaluate(a[i]!, ctx)) : [[undefined]]);

/** Numbers for aggregate functions: cells contribute only numbers; direct arguments are coerced. */
function numbers(a: readonly Node[], ctx: EvalCtx, includeText = false): number[] {
  const out: number[] = [];
  // Missing arguments are skipped; ranges and arrays contribute only numbers (and text/booleans when includeText)
  for (const node of a) {
    if (node.k === "missing") continue;
    const v = evaluate(node, ctx);
    if (isRange(v) || isMatrix(v)) {
      for (const row of cells(ctx, v)) for (const x of row) {
        if (x instanceof FErr) throw new ErrSignal(x);
        if (typeof x === "number") out.push(x);
        else if (includeText && x !== undefined) out.push(typeof x === "boolean" ? (x ? 1 : 0) : 0);
      }
    // Scalars are coerced to numbers; errors propagate
    } else out.push(toNum(check(v)));
  }
  return out;
}
/** Flattens values (any type) from arguments. */
function flat(a: readonly Node[], ctx: EvalCtx): Scalar[] {
  return a.flatMap((n) => (n.k === "missing" ? [] : cells(ctx, evaluate(n, ctx)).flat()));
}

/** Criteria matcher for *IF(S) functions: "<5", ">=x", "<>a", "a*", "?b", plain values. */
export function criteria(c: Scalar): (v: Scalar) => boolean {
  if (typeof c === "number" || typeof c === "boolean") return (v) => compare(v, c) === 0 && v !== undefined;
  const s = c === undefined ? "" : toStr(c);
  const m = /^(<=|>=|<>|<|>|=)?([\s\S]*)$/.exec(s)!;
  const op = m[1] ?? "=", rhs = m[2] ?? "";
  const num = rhs.trim() !== "" && Number.isFinite(Number(rhs)) ? Number(rhs) : undefined;
  // Wildcards: * any run, ? one char, ~ escapes
  const wild = /[*?]/.test(rhs) && (op === "=" || op === "<>") ? new RegExp(`^${rhs.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/~\*/g, "\uE000").replace(/~\?/g, "\uE001").replace(/\*/g, "[\\s\\S]*").replace(/\?/g, "[\\s\\S]").replace(/\uE000/g, "\\*").replace(/\uE001/g, "\\?")}$`, "i") : undefined;
  return (v) => {
    if (wild) { const ok = typeof v === "string" && wild.test(v); return op === "=" ? ok : !ok; }
    // Empty criterion matches blank cells
    if (rhs === "" && op === "=") return v === undefined || v === "";
    if (rhs === "" && op === "<>") return v !== undefined && v !== "";
    // Numeric criteria only match numbers; any other value simply counts as "not equal"
    const target: Scalar = num !== undefined ? num : rhs;
    if (num !== undefined && typeof v !== "number") return op === "<>";
    const d = compare(v, target);
    switch (op) { case "<": return d < 0; case ">": return d > 0; case "<=": return d <= 0; case ">=": return d >= 0; case "<>": return d !== 0; default: return d === 0 && v !== undefined; }
  };
}

/** Indices where every (range, criterion) pair matches (COUNTIFS/SUMIFS). */
function matchMask(a: readonly Node[], ctx: EvalCtx, start: number): boolean[][] {
  let mask: boolean[][] | undefined;
  // AND together the masks of each (range, criterion) pair
  for (let i = start; i + 1 < a.length; i += 2) {
    const grid = G(a, i, ctx), test = criteria(S(a, i + 1, ctx));
    const m = grid.map((row) => row.map(test));
    mask = mask ? mask.map((row, r) => row.map((x, c) => x && (m[r]?.[c] ?? false))) : m;
  }
  // No criteria pairs: an empty mask
  return mask ?? [];
}

/** Aggregates over the cells selected by a mask. */
function masked(grid: Scalar[][], mask: boolean[][]): number[] {
  const out: number[] = [];
  mask.forEach((row, r) => row.forEach((ok, c) => { const v = grid[r]?.[c]; if (ok && typeof v === "number") out.push(v); }));
  return out;
}

const sum = (xs: readonly number[]): number => xs.reduce((a, b) => a + b, 0);
const mean = (xs: readonly number[]): number => { if (!xs.length) throw new ErrSignal(DIV0); return sum(xs) / xs.length; };
const variance = (xs: readonly number[], sample: boolean): number => { const n = xs.length; if (n < (sample ? 2 : 1)) throw new ErrSignal(DIV0); const m = sum(xs) / n; return sum(xs.map((x) => (x - m) ** 2)) / (n - (sample ? 1 : 0)); };
/** Rounds with Excel semantics. */
function round(x: number, d: number, mode: "near" | "up" | "down"): number {
  const k = Math.pow(10, Math.trunc(d));
  // Work on the decimal-shifted string form to avoid 1.005*100 = 100.49999
  const shifted = Number(`${Math.abs(x)}e${Math.trunc(d)}`);
  const s = Number.isFinite(shifted) ? shifted : Math.abs(x) * k;
  const r = mode === "near" ? Math.round(s + 1e-9) : mode === "up" ? Math.ceil(s - 1e-9) : Math.floor(s + 1e-9);
  return Math.sign(x) * Number(`${r}e${-Math.trunc(d)}`);
}

/** Lookup in a row or column: exact or approximate (sorted ascending) match position, or -1. */
function lookupIndex(vec: Scalar[], key: Scalar, mode: number): number {
  // Exact match, with wildcards when the key is text containing * or ?
  if (mode === 0) {
    const test = typeof key === "string" && /[*?]/.test(key) ? criteria(key) : (v: Scalar) => compare(v, key) === 0 && v !== undefined;
    return vec.findIndex(test);
  }
  // Approximate: largest value ≤ key (mode 1) or smallest ≥ key (mode −1)
  let best = -1;
  for (let i = 0; i < vec.length; i++) {
    const v = vec[i];
    if (v === undefined) continue;
    const d = compare(v, key);
    if (mode === 1 ? d <= 0 : d >= 0) best = i; else if (mode === 1) break;
  }
  return best;
}

/** Date parts of a serial argument. */
const ymd = (a: readonly Node[], i: number, ctx: EvalCtx): { y: number; m: number; d: number } => serialToYmd(N(a, i, ctx), ctx.wb.date1904);
/** Today's serial (fractional part = time of day, UTC). */
const nowSerial = (ctx: EvalCtx): number => { const ms = ctx.now(); return ymdToSerial(new Date(ms).getUTCFullYear(), new Date(ms).getUTCMonth() + 1, new Date(ms).getUTCDate(), ctx.wb.date1904) + (ms % 86400000) / 86400000; };

/** The function table. */
export const FUNCTIONS: Readonly<Record<string, Fn>> = {
  // ---- math ----
  SUM: (a, c) => sum(numbers(a, c)),
  PRODUCT: (a, c) => numbers(a, c).reduce((x, y) => x * y, 1),
  SUMSQ: (a, c) => sum(numbers(a, c).map((x) => x * x)),
  SUMPRODUCT: (a, c) => {
    // Element-wise product of equally sized arrays; non-numbers count as 0
    const grids = a.map((_, i) => G(a, i, c));
    const g0 = grids[0] ?? [];
    let total = 0;
    g0.forEach((row, r) => row.forEach((_, col) => { let p = 1; for (const g of grids) { const v = g[r]?.[col]; if (v instanceof FErr) throw new ErrSignal(v); p *= typeof v === "number" ? v : typeof v === "boolean" ? (v ? 1 : 0) : 0; } total += p; }));
    return total;
  },
  SUMIF: (a, c) => { const test = criteria(S(a, 1, c)); const g = G(a, 0, c), sg = a[2] ? G(a, 2, c) : g; return sum(masked(sg, g.map((r) => r.map(test)))); },
  SUMIFS: (a, c) => sum(masked(G(a, 0, c), matchMask(a, c, 1))),
  COUNTIF: (a, c) => { const test = criteria(S(a, 1, c)); return G(a, 0, c).flat().filter(test).length; },
  COUNTIFS: (a, c) => matchMask(a, c, 0).flat().filter(Boolean).length,
  AVERAGEIF: (a, c) => { const test = criteria(S(a, 1, c)); const g = G(a, 0, c), ag = a[2] ? G(a, 2, c) : g; return mean(masked(ag, g.map((r) => r.map(test)))); },
  AVERAGEIFS: (a, c) => mean(masked(G(a, 0, c), matchMask(a, c, 1))),
  MAXIFS: (a, c) => { const xs = masked(G(a, 0, c), matchMask(a, c, 1)); return xs.length ? Math.max(...xs) : 0; },
  MINIFS: (a, c) => { const xs = masked(G(a, 0, c), matchMask(a, c, 1)); return xs.length ? Math.min(...xs) : 0; },
  ABS: (a, c) => Math.abs(N(a, 0, c)),
  SIGN: (a, c) => Math.sign(N(a, 0, c)),
  INT: (a, c) => Math.floor(N(a, 0, c)),
  TRUNC: (a, c) => round(N(a, 0, c), N(a, 1, c, 0), "down"),
  ROUND: (a, c) => round(N(a, 0, c), N(a, 1, c, 0), "near"),
  ROUNDUP: (a, c) => round(N(a, 0, c), N(a, 1, c, 0), "up"),
  ROUNDDOWN: (a, c) => round(N(a, 0, c), N(a, 1, c, 0), "down"),
  MROUND: (a, c) => { const x = N(a, 0, c), m = N(a, 1, c); if (m === 0) return 0; if (Math.sign(x) !== Math.sign(m) && x !== 0) return NUM; return round(x / m, 0, "near") * m; },
  CEILING: (a, c) => { const x = N(a, 0, c), s = N(a, 1, c, 1); return s === 0 ? 0 : Math.ceil(x / s - 1e-12) * s; },
  "CEILING.MATH": (a, c) => { const x = N(a, 0, c), s = Math.abs(N(a, 1, c, 1)) || 1; return Math.ceil(x / s - 1e-12) * s; },
  FLOOR: (a, c) => { const x = N(a, 0, c), s = N(a, 1, c, 1); if (s === 0) return DIV0; return Math.floor(x / s + 1e-12) * s; },
  "FLOOR.MATH": (a, c) => { const x = N(a, 0, c), s = Math.abs(N(a, 1, c, 1)) || 1; return Math.floor(x / s + 1e-12) * s; },
  MOD: (a, c) => { const x = N(a, 0, c), d = N(a, 1, c); if (d === 0) return DIV0; return x - d * Math.floor(x / d); },
  QUOTIENT: (a, c) => { const d = N(a, 1, c); if (d === 0) return DIV0; return Math.trunc(N(a, 0, c) / d); },
  POWER: (a, c) => { const r = Math.pow(N(a, 0, c), N(a, 1, c)); return Number.isFinite(r) ? r : NUM; },
  SQRT: (a, c) => { const x = N(a, 0, c); return x < 0 ? NUM : Math.sqrt(x); },
  EXP: (a, c) => Math.exp(N(a, 0, c)),
  LN: (a, c) => { const x = N(a, 0, c); return x <= 0 ? NUM : Math.log(x); },
  LOG: (a, c) => { const x = N(a, 0, c), b = N(a, 1, c, 10); return x <= 0 || b <= 0 || b === 1 ? NUM : Math.log(x) / Math.log(b); },
  LOG10: (a, c) => { const x = N(a, 0, c); return x <= 0 ? NUM : Math.log10(x); },
  PI: () => Math.PI,
  SIN: (a, c) => Math.sin(N(a, 0, c)), COS: (a, c) => Math.cos(N(a, 0, c)), TAN: (a, c) => Math.tan(N(a, 0, c)),
  ASIN: (a, c) => { const x = N(a, 0, c); return Math.abs(x) > 1 ? NUM : Math.asin(x); },
  ACOS: (a, c) => { const x = N(a, 0, c); return Math.abs(x) > 1 ? NUM : Math.acos(x); },
  ATAN: (a, c) => Math.atan(N(a, 0, c)), ATAN2: (a, c) => { const x = N(a, 0, c), y = N(a, 1, c); return x === 0 && y === 0 ? DIV0 : Math.atan2(y, x); },
  DEGREES: (a, c) => (N(a, 0, c) * 180) / Math.PI, RADIANS: (a, c) => (N(a, 0, c) * Math.PI) / 180,
  FACT: (a, c) => { const n = Math.floor(N(a, 0, c)); if (n < 0 || n > 170) return NUM; let r = 1; for (let i = 2; i <= n; i++) r *= i; return r; },
  GCD: (a, c) => numbers(a, c).map((x) => Math.floor(Math.abs(x))).reduce((x, y) => { while (y) [x, y] = [y, x % y]; return x; }, 0),
  LCM: (a, c) => numbers(a, c).map((x) => Math.floor(Math.abs(x))).reduce((x, y) => { if (!x || !y) return 0; let g = x, h = y; while (h) [g, h] = [h, g % h]; return (x * y) / g; }, 1),
  EVEN: (a, c) => { const x = N(a, 0, c); const r = Math.ceil(Math.abs(x) / 2) * 2; return x < 0 ? -r : r; },
  ODD: (a, c) => { const x = N(a, 0, c); let r = Math.ceil(Math.abs(x)); if (r % 2 === 0) r++; return x < 0 ? -r : r; },
  RAND: () => Math.random(),
  RANDBETWEEN: (a, c) => { const lo = Math.ceil(N(a, 0, c)), hi = Math.floor(N(a, 1, c)); return lo > hi ? NUM : lo + Math.floor(Math.random() * (hi - lo + 1)); },
  // ---- statistics ----
  AVERAGE: (a, c) => mean(numbers(a, c)),
  AVERAGEA: (a, c) => mean(numbers(a, c, true)),
  MIN: (a, c) => { const xs = numbers(a, c); return xs.length ? Math.min(...xs) : 0; },
  MAX: (a, c) => { const xs = numbers(a, c); return xs.length ? Math.max(...xs) : 0; },
  MINA: (a, c) => { const xs = numbers(a, c, true); return xs.length ? Math.min(...xs) : 0; },
  MAXA: (a, c) => { const xs = numbers(a, c, true); return xs.length ? Math.max(...xs) : 0; },
  COUNT: (a, c) => flat(a, c).filter((v) => typeof v === "number").length,
  COUNTA: (a, c) => flat(a, c).filter((v) => v !== undefined && v !== "").length,
  COUNTBLANK: (a, c) => G(a, 0, c).flat().filter((v) => v === undefined || v === "").length,
  MEDIAN: (a, c) => { const xs = numbers(a, c).sort((x, y) => x - y); if (!xs.length) return NUM; const m = xs.length >> 1; return xs.length % 2 ? xs[m]! : (xs[m - 1]! + xs[m]!) / 2; },
  MODE: (a, c) => { const counts = new Map<number, number>(); for (const x of numbers(a, c)) counts.set(x, (counts.get(x) ?? 0) + 1); let best: number | undefined, n = 1; for (const [x, k] of counts) if (k > n) { best = x; n = k; } return best ?? NA; },
  "MODE.SNGL": (a, c) => FUNCTIONS.MODE!(a, c),
  STDEV: (a, c) => Math.sqrt(variance(numbers(a, c), true)), "STDEV.S": (a, c) => Math.sqrt(variance(numbers(a, c), true)),
  STDEVP: (a, c) => Math.sqrt(variance(numbers(a, c), false)), "STDEV.P": (a, c) => Math.sqrt(variance(numbers(a, c), false)),
  VAR: (a, c) => variance(numbers(a, c), true), "VAR.S": (a, c) => variance(numbers(a, c), true),
  VARP: (a, c) => variance(numbers(a, c), false), "VAR.P": (a, c) => variance(numbers(a, c), false),
  LARGE: (a, c) => { const xs = numbers([a[0]!], c).sort((x, y) => y - x); const k = Math.floor(N(a, 1, c)); return k < 1 || k > xs.length ? NUM : xs[k - 1]!; },
  SMALL: (a, c) => { const xs = numbers([a[0]!], c).sort((x, y) => x - y); const k = Math.floor(N(a, 1, c)); return k < 1 || k > xs.length ? NUM : xs[k - 1]!; },
  RANK: (a, c) => { const x = N(a, 0, c), xs = numbers([a[1]!], c), asc = N(a, 2, c, 0) !== 0; if (!xs.includes(x)) return NA; return 1 + xs.filter((y) => (asc ? y < x : y > x)).length; },
  "RANK.EQ": (a, c) => FUNCTIONS.RANK!(a, c),
  PERCENTILE: (a, c) => { const xs = numbers([a[0]!], c).sort((x, y) => x - y), k = N(a, 1, c); if (!xs.length || k < 0 || k > 1) return NUM; const p = k * (xs.length - 1), lo = Math.floor(p); return xs[lo]! + ((xs[Math.min(lo + 1, xs.length - 1)] ?? 0) - xs[lo]!) * (p - lo); },
  "PERCENTILE.INC": (a, c) => FUNCTIONS.PERCENTILE!(a, c),
  QUARTILE: (a, c) => { const q = Math.floor(N(a, 1, c)); if (q < 0 || q > 4) return NUM; return FUNCTIONS.PERCENTILE!([a[0]!, { k: "num", v: q / 4 }], c); },
  // ---- logic ----
  IF: (a, c) => (B(a, 0, c) ? (a[1] ? evaluate(a[1], c) : true) : a[2] ? evaluate(a[2], c) : false),
  IFS: (a, c) => { for (let i = 0; i + 1 < a.length; i += 2) if (B(a, i, c)) return evaluate(a[i + 1]!, c); return NA; },
  IFERROR: (a, c) => { const v = guard(() => S(a, 0, c)); return v instanceof FErr ? S(a, 1, c) : evaluate(a[0]!, c); },
  IFNA: (a, c) => { const v = guard(() => S(a, 0, c)); return v instanceof FErr && v.code === "#N/A" ? S(a, 1, c) : evaluate(a[0]!, c); },
  AND: (a, c) => flat(a, c).filter((v) => v !== undefined && typeof v !== "string").every((v) => toBool(check(v))),
  OR: (a, c) => flat(a, c).filter((v) => v !== undefined && typeof v !== "string").some((v) => toBool(check(v))),
  XOR: (a, c) => flat(a, c).filter((v) => v !== undefined && typeof v !== "string").filter((v) => toBool(check(v))).length % 2 === 1,
  NOT: (a, c) => !B(a, 0, c),
  TRUE: () => true, FALSE: () => false,
  SWITCH: (a, c) => { const v = S(a, 0, c); for (let i = 1; i + 1 < a.length; i += 2) if (compare(v, S(a, i, c)) === 0) return evaluate(a[i + 1]!, c); return a.length % 2 === 0 ? evaluate(a[a.length - 1]!, c) : NA; },
  CHOOSE: (a, c) => { const i = Math.floor(N(a, 0, c)); return i < 1 || i >= a.length ? VALUE : evaluate(a[i]!, c); },
  // ---- text ----
  CONCATENATE: (a, c) => a.map((_, i) => T(a, i, c)).join(""),
  CONCAT: (a, c) => flat(a, c).map((v) => toStr(check(v))).join(""),
  TEXTJOIN: (a, c) => { const sep = T(a, 0, c), skip = B(a, 1, c, true); return flat(a.slice(2), c).map((v) => toStr(check(v))).filter((s) => !skip || s !== "").join(sep); },
  LEN: (a, c) => T(a, 0, c).length,
  LEFT: (a, c) => { const n = N(a, 1, c, 1); return n < 0 ? VALUE : T(a, 0, c).slice(0, n); },
  RIGHT: (a, c) => { const n = N(a, 1, c, 1); const s = T(a, 0, c); return n < 0 ? VALUE : n === 0 ? "" : s.slice(-n); },
  MID: (a, c) => { const s = T(a, 0, c), st = N(a, 1, c), n = N(a, 2, c); return st < 1 || n < 0 ? VALUE : s.substr(st - 1, n); },
  UPPER: (a, c) => T(a, 0, c).toUpperCase(),
  LOWER: (a, c) => T(a, 0, c).toLowerCase(),
  PROPER: (a, c) => T(a, 0, c).toLowerCase().replace(/(^|[^A-Za-z\u00c0-\u024f])([a-z\u00e0-\u024f])/g, (_m, p: string, ch: string) => p + ch.toUpperCase()),
  TRIM: (a, c) => T(a, 0, c).replace(/ +/g, " ").trim(),
  CLEAN: (a, c) => [...T(a, 0, c)].filter((ch) => ch.charCodeAt(0) >= 32).join(""),
  SUBSTITUTE: (a, c) => {
    const s = T(a, 0, c), from = T(a, 1, c), to = T(a, 2, c);
    if (!from) return s;
    // Optional instance number replaces only that occurrence
    if (a[3]) { const n = N(a, 3, c); let k = 0; return s.split(from).reduce((acc, part, i) => (i === 0 ? part : acc + (++k === n ? to : from) + part), ""); }
    return s.split(from).join(to);
  },
  REPLACE: (a, c) => { const s = T(a, 0, c), st = N(a, 1, c), n = N(a, 2, c); return st < 1 || n < 0 ? VALUE : s.slice(0, st - 1) + T(a, 3, c) + s.slice(st - 1 + n); },
  FIND: (a, c) => { const i = T(a, 1, c).indexOf(T(a, 0, c), N(a, 2, c, 1) - 1); return i < 0 ? VALUE : i + 1; },
  SEARCH: (a, c) => { const pat = T(a, 0, c), s = T(a, 1, c), st = N(a, 2, c, 1) - 1; const re = new RegExp(pat.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*").replace(/\?/g, "."), "i"); const m = re.exec(s.slice(st)); return m ? m.index + st + 1 : VALUE; },
  REPT: (a, c) => { const n = Math.floor(N(a, 1, c)); return n < 0 || n * T(a, 0, c).length > 32767 ? VALUE : T(a, 0, c).repeat(n); },
  EXACT: (a, c) => T(a, 0, c) === T(a, 1, c),
  CHAR: (a, c) => { const n = Math.floor(N(a, 0, c)); return n < 1 || n > 255 ? VALUE : String.fromCharCode(n); },
  CODE: (a, c) => { const s = T(a, 0, c); return s ? s.charCodeAt(0) : VALUE; },
  UNICHAR: (a, c) => { const n = Math.floor(N(a, 0, c)); return n < 1 || n > 0x10ffff ? VALUE : String.fromCodePoint(n); },
  UNICODE: (a, c) => { const s = T(a, 0, c); return s ? s.codePointAt(0)! : VALUE; },
  VALUE: (a, c) => toNum(check(S(a, 0, c))),
  T: (a, c) => { const v = S(a, 0, c); return typeof v === "string" ? v : ""; },
  N: (a, c) => { const v = S(a, 0, c); return typeof v === "number" ? v : typeof v === "boolean" ? (v ? 1 : 0) : 0; },
  TEXT: (a, c) => { const v = check(S(a, 0, c)); return formatValue(typeof v === "number" ? v : toStr(v), T(a, 1, c), { date1904: c.wb.date1904 }).text; },
  FIXED: (a, c) => { const d = N(a, 1, c, 2); const x = round(N(a, 0, c), d, "near"); const s = x.toFixed(Math.max(0, d)); return B(a, 2, c) ? s : s.replace(/\B(?=(\d{3})+(?!\d))/g, ","); },
  // ---- lookup and reference ----
  VLOOKUP: (a, c) => {
    const key = check(S(a, 0, c)), table = G(a, 1, c), col = Math.floor(N(a, 2, c)), approx = B(a, 3, c, true);
    // VLOOKUP: 1-based column within the table; the key is searched in the first column
    if (col < 1 || col > (table[0]?.length ?? 0)) return REF;
    const i = lookupIndex(table.map((r) => r[0]), key, approx ? 1 : 0);
    return i < 0 ? NA : table[i]![col - 1];
  },
  HLOOKUP: (a, c) => {
    const key = check(S(a, 0, c)), table = G(a, 1, c), row = Math.floor(N(a, 2, c)), approx = B(a, 3, c, true);
    // HLOOKUP: 1-based row within the table; the key is searched in the first row
    if (row < 1 || row > table.length) return REF;
    const i = lookupIndex([...(table[0] ?? [])], key, approx ? 1 : 0);
    return i < 0 ? NA : table[row - 1]![i];
  },
  MATCH: (a, c) => { const key = check(S(a, 0, c)), g = G(a, 1, c); const vec = g.length === 1 ? g[0]! : g.map((r) => r[0]); const mode = N(a, 2, c, 1); const i = mode === -1 ? lookupIndex(vec, key, -1) : lookupIndex(vec, key, mode === 0 ? 0 : 1); return i < 0 ? NA : i + 1; },
  XLOOKUP: (a, c) => {
    const key = check(S(a, 0, c)), look = G(a, 1, c).flat(), ret = G(a, 2, c);
    const i = lookupIndex(look, key, N(a, 4, c, 0) === 0 ? 0 : N(a, 4, c) === -1 ? -1 : 1);
    if (i < 0) return a[3] && a[3].k !== "missing" ? S(a, 3, c) : NA;
    // The return array may be a column (one value per row) or a row
    return ret.length === look.length ? ret[i]![0] : ret[0]![i];
  },
  LOOKUP: (a, c) => { const key = check(S(a, 0, c)), g = G(a, 1, c); const vec = g.length === 1 ? g[0]! : g.map((r) => r[0]); const i = lookupIndex(vec, key, 1); if (i < 0) return NA; const r = a[2] ? G(a, 2, c).flat() : vec; return r[i]; },
  INDEX: (a, c) => {
    // INDEX over a reference returns a reference (cell, row or column); over an array, a value
    const v = evaluate(a[0]!, c);
    const r = Math.floor(N(a, 1, c, 0)), col = Math.floor(N(a, 2, c, 0));
    if (isRange(v)) {
      const rr = clampRange(c.wb, v);
      // Row 0 / column 0 select a whole column / row
      const row = r === 0 ? undefined : v.r0 + r - 1, cc = col === 0 ? (v.c0 === v.c1 ? v.c0 : undefined) : v.c0 + col - 1;
      if ((row !== undefined && row > v.r1) || (cc !== undefined && cc > v.c1)) return REF;
      if (row !== undefined && cc !== undefined) return c.cell(v.sheet, row, cc);
      if (row !== undefined) return { ...v, r0: row, r1: row };
      if (cc !== undefined) return { ...rr, c0: cc, c1: cc };
      return v;
    }
    const g = cells(c, v);
    const row = g.length === 1 && col === 0 ? 1 : r, cc = g.length === 1 && col === 0 ? r : col || 1;
    return g[row - 1]?.[cc - 1] ?? REF;
  },
  ROW: (a, c) => { if (!a[0]) return c.row + 1; const v = evaluate(a[0], c); return isRange(v) ? v.r0 + 1 : VALUE; },
  COLUMN: (a, c) => { if (!a[0]) return c.col + 1; const v = evaluate(a[0], c); return isRange(v) ? v.c0 + 1 : VALUE; },
  ROWS: (a, c) => { const v = evaluate(a[0]!, c); return isRange(v) ? v.r1 - v.r0 + 1 : cells(c, v).length; },
  COLUMNS: (a, c) => { const v = evaluate(a[0]!, c); return isRange(v) ? v.c1 - v.c0 + 1 : cells(c, v)[0]?.length ?? 1; },
  OFFSET: (a, c) => {
    const v = evaluate(a[0]!, c);
    if (!isRange(v)) return VALUE;
    // OFFSET: shift by rows and columns; height and width default to the source size
    const dr = Math.floor(N(a, 1, c)), dc = Math.floor(N(a, 2, c));
    const h = a[3] && a[3].k !== "missing" ? Math.floor(N(a, 3, c)) : v.r1 - v.r0 + 1, w = a[4] && a[4].k !== "missing" ? Math.floor(N(a, 4, c)) : v.c1 - v.c0 + 1;
    const r0 = v.r0 + dr, c0 = v.c0 + dc;
    if (r0 < 0 || c0 < 0 || h < 1 || w < 1) return REF;
    // The shifted reference may extend past the used area; reads clamp later
    return { k: "range", sheet: v.sheet, r0, c0, r1: r0 + h - 1, c1: c0 + w - 1 };
  },
  INDIRECT: (a, c) => { const r = parseRefText(T(a, 0, c), c.sheet); return r ? c.cell(r.sheet, r.row, r.col) : REF; },
  ADDRESS: (a, c) => {
    const r = Math.floor(N(a, 0, c)), col = Math.floor(N(a, 1, c)), abs = N(a, 2, c, 1);
    if (r < 1 || col < 1) return VALUE;
    // ADDRESS: column number to letters (bijective base 26), then $ markers by the abs mode
    let s = "", n = col; while (n > 0) { const m = (n - 1) % 26; s = String.fromCharCode(65 + m) + s; n = Math.floor((n - 1) / 26); }
    return `${abs === 1 || abs === 3 ? "$" : ""}${s}${abs === 1 || abs === 2 ? "$" : ""}${r}`;
  },
  TRANSPOSE: (a, c) => { const g = G(a, 0, c); return { k: "matrix", rows: (g[0] ?? []).map((_, i) => g.map((r) => r[i])) } as Matrix; },
  // ---- information ----
  ISBLANK: (a, c) => S(a, 0, c) === undefined,
  ISNUMBER: (a, c) => typeof guard(() => S(a, 0, c)) === "number",
  ISTEXT: (a, c) => typeof guard(() => S(a, 0, c)) === "string",
  ISNONTEXT: (a, c) => typeof guard(() => S(a, 0, c)) !== "string",
  ISLOGICAL: (a, c) => typeof guard(() => S(a, 0, c)) === "boolean",
  ISERROR: (a, c) => guard(() => S(a, 0, c)) instanceof FErr,
  ISERR: (a, c) => { const v = guard(() => S(a, 0, c)); return v instanceof FErr && v.code !== "#N/A"; },
  ISNA: (a, c) => { const v = guard(() => S(a, 0, c)); return v instanceof FErr && v.code === "#N/A"; },
  ISEVEN: (a, c) => Math.floor(Math.abs(N(a, 0, c))) % 2 === 0,
  ISODD: (a, c) => Math.floor(Math.abs(N(a, 0, c))) % 2 === 1,
  NA: () => NA,
  // ---- date and time ----
  DATE: (a, c) => ymdToSerial(Math.floor(N(a, 0, c)), Math.floor(N(a, 1, c)), Math.floor(N(a, 2, c)), c.wb.date1904),
  TIME: (a, c) => ((N(a, 0, c) * 3600 + N(a, 1, c) * 60 + N(a, 2, c)) / 86400) % 1,
  TODAY: (_a, c) => Math.floor(nowSerial(c)),
  NOW: (_a, c) => nowSerial(c),
  YEAR: (a, c) => ymd(a, 0, c).y, MONTH: (a, c) => ymd(a, 0, c).m, DAY: (a, c) => ymd(a, 0, c).d,
  HOUR: (a, c) => Math.floor((N(a, 0, c) % 1) * 24 + 1e-9), MINUTE: (a, c) => Math.floor(((N(a, 0, c) % 1) * 1440 + 1e-9) % 60), SECOND: (a, c) => Math.round(((N(a, 0, c) % 1) * 86400) % 60) % 60,
  WEEKDAY: (a, c) => { const d = weekday(N(a, 0, c), c.wb.date1904), t = N(a, 1, c, 1); return t === 2 ? ((d + 6) % 7) + 1 : t === 3 ? (d + 6) % 7 : d + 1; },
  WEEKNUM: (a, c) => { const s = Math.floor(N(a, 0, c)); const { y } = serialToYmd(s, c.wb.date1904); const jan1 = ymdToSerial(y, 1, 1, c.wb.date1904); return Math.floor((s - jan1 + weekday(jan1, c.wb.date1904)) / 7) + 1; },
  EDATE: (a, c) => { const { y, m, d } = ymd(a, 0, c); const k = Math.trunc(N(a, 1, c)); const last = serialToYmd(ymdToSerial(y, m + k + 1, 0, c.wb.date1904), c.wb.date1904).d; return ymdToSerial(y, m + k, Math.min(d, last), c.wb.date1904); },
  EOMONTH: (a, c) => { const { y, m } = ymd(a, 0, c); return ymdToSerial(y, m + Math.trunc(N(a, 1, c)) + 1, 0, c.wb.date1904); },
  DAYS: (a, c) => Math.floor(N(a, 0, c)) - Math.floor(N(a, 1, c)),
  DATEDIF: (a, c) => {
    const s = Math.floor(N(a, 0, c)), e = Math.floor(N(a, 1, c)), u = T(a, 2, c).toUpperCase();
    if (e < s) return NUM;
    const A = serialToYmd(s, c.wb.date1904), Z = serialToYmd(e, c.wb.date1904);
    // DATEDIF: whole months between the dates, minus one when the end day precedes the start day
    const months = (Z.y - A.y) * 12 + Z.m - A.m - (Z.d < A.d ? 1 : 0);
    switch (u) { case "D": return e - s; case "M": return months; case "Y": return Math.floor(months / 12); case "YM": return months % 12; case "MD": return Z.d >= A.d ? Z.d - A.d : e - ymdToSerial(Z.y, Z.m - 1, A.d, c.wb.date1904); case "YD": return e - ymdToSerial(Z.y - (Z.m < A.m || (Z.m === A.m && Z.d < A.d) ? 1 : 0), A.m, A.d, c.wb.date1904); default: return NUM; }
  },
  DATEVALUE: (a, c) => { const t = Date.parse(T(a, 0, c)); if (Number.isNaN(t)) return VALUE; const d = new Date(t); return ymdToSerial(d.getFullYear(), d.getMonth() + 1, d.getDate(), c.wb.date1904); },
  // ---- financial ----
  PMT: (a, c) => { const r = N(a, 0, c), n = N(a, 1, c), pv = N(a, 2, c), fv = N(a, 3, c, 0), t = N(a, 4, c, 0); if (n === 0) return NUM; if (r === 0) return -(pv + fv) / n; const f = Math.pow(1 + r, n); return (-r * (pv * f + fv)) / ((1 + r * t) * (f - 1)); },
  FV: (a, c) => { const r = N(a, 0, c), n = N(a, 1, c), pmt = N(a, 2, c), pv = N(a, 3, c, 0), t = N(a, 4, c, 0); if (r === 0) return -(pv + pmt * n); const f = Math.pow(1 + r, n); return -(pv * f + (pmt * (1 + r * t) * (f - 1)) / r); },
  PV: (a, c) => { const r = N(a, 0, c), n = N(a, 1, c), pmt = N(a, 2, c), fv = N(a, 3, c, 0), t = N(a, 4, c, 0); if (r === 0) return -(fv + pmt * n); const f = Math.pow(1 + r, n); return -(fv + (pmt * (1 + r * t) * (f - 1)) / r) / f; },
  NPV: (a, c) => { const r = N(a, 0, c); return numbers(a.slice(1), c).reduce((acc, x, i) => acc + x / Math.pow(1 + r, i + 1), 0); },
  NPER: (a, c) => { const r = N(a, 0, c), pmt = N(a, 1, c), pv = N(a, 2, c), fv = N(a, 3, c, 0); if (r === 0) return pmt === 0 ? NUM : -(pv + fv) / pmt; const v = Math.log((pmt - fv * r) / (pmt + pv * r)) / Math.log(1 + r); return Number.isFinite(v) ? v : NUM; },
};
