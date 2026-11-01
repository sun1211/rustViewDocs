// Formula values and coercions (GridCraft `core::Value`, `CellError`).

/** An error value such as #DIV/0!. */
export class FErr { constructor(readonly code: string) {} }
/** A scalar: number, text, boolean, error, or undefined for a blank cell. */
export type Scalar = number | string | boolean | FErr | undefined;
/** A reference to a block of cells. */
export interface RangeVal { readonly k: "range"; readonly sheet: string; readonly r0: number; readonly c0: number; readonly r1: number; readonly c1: number }
/** An array value (array constants and element-wise results). */
export interface Matrix { readonly k: "matrix"; readonly rows: readonly (readonly Scalar[])[] }
/** Any value. */
export type Value = Scalar | RangeVal | Matrix;

/** Common errors. */
export const DIV0 = new FErr("#DIV/0!"), NA = new FErr("#N/A"), NAME = new FErr("#NAME?"), NUM = new FErr("#NUM!"), REF = new FErr("#REF!"), VALUE = new FErr("#VALUE!");

/** True for range values. */
export const isRange = (v: Value): v is RangeVal => typeof v === "object" && !(v instanceof FErr) && (v as RangeVal).k === "range";
/** True for matrix values. */
export const isMatrix = (v: Value): v is Matrix => typeof v === "object" && !(v instanceof FErr) && (v as Matrix).k === "matrix";

/** Thrown inside functions to return an error value early. */
export class ErrSignal { constructor(readonly err: FErr) {} }

/** Scalar → number (Excel coercion): text that looks numeric converts, other text is #VALUE!. */
export function toNum(v: Scalar): number {
  // Excel coercion: blank is 0, booleans 1/0, numeric text (and percent text) parses, errors propagate
  if (typeof v === "number") return v;
  if (v === undefined) return 0;
  if (typeof v === "boolean") return v ? 1 : 0;
  if (v instanceof FErr) throw new ErrSignal(v);
  const t = v.trim();
  // Percent text and plain numbers convert; anything else is a #VALUE! error
  if (/^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?%$/i.test(t)) return Number(t.slice(0, -1)) / 100;
  if (t !== "" && Number.isFinite(Number(t))) return Number(t);
  throw new ErrSignal(VALUE);
}
/** Scalar → text (numbers in General format). */
export function toStr(v: Scalar): string {
  // Blank is "", booleans upper-case, numbers at 15 significant digits
  if (v === undefined) return "";
  if (typeof v === "boolean") return v ? "TRUE" : "FALSE";
  if (v instanceof FErr) throw new ErrSignal(v);
  if (typeof v === "number") return Number.isInteger(v) ? String(v) : String(Number(v.toPrecision(15)));
  return v;
}
/** Scalar → boolean ("TRUE"/"FALSE" text converts; other text is #VALUE!). */
export function toBool(v: Scalar): boolean {
  // Booleans pass through; blank is FALSE; numbers are true when non-zero
  if (typeof v === "boolean") return v;
  if (v === undefined) return false;
  if (typeof v === "number") return v !== 0;
  if (v instanceof FErr) throw new ErrSignal(v);
  // Text is only TRUE or FALSE (case-insensitive), otherwise #VALUE!
  const u = v.toUpperCase();
  if (u === "TRUE") return true;
  if (u === "FALSE") return false;
  throw new ErrSignal(VALUE);
}
