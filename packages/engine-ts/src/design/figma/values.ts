// Small readers over decoded Figma values: guids, matrices, sizes, colours and the "view" of a node through its override rows. Everything is total: a
// missing or wrong-typed field takes its default and never throws.
// Engine: $FIGCRAFT format (fig/map: guid, matrix, size, View, num).

import type { Matrix } from "../../pdf/geometry.js";
import { arr, bool, isRec, num, str, type Rec } from "../../vector/model.js";
import type { DColor } from "../model.js";

/** A decoded object. */
export type K = Rec;

/** The key of a guid value `{sessionID, localID}` (`"session:local"`); undefined when it is not one. */
export function guidKey(v: unknown): string | undefined {
  if (!isRec(v)) return undefined;
  const s = v["sessionID"], l = v["localID"];
  return typeof s === "number" && typeof l === "number" && Number.isFinite(s) && Number.isFinite(l) ? `${s}:${l}` : undefined;
}

/** A transform `{m00, m01, m02, m10, m11, m12}` as the engine's matrix `[a, b, c, d, e, f]` (x' = a·x + c·y + e); undefined unless every term is finite. */
export function matrixOf(v: unknown): Matrix | undefined {
  if (!isRec(v)) return undefined;
  const m: Matrix = [v["m00"], v["m10"], v["m01"], v["m11"], v["m02"], v["m12"]].map((x) => (typeof x === "number" && Number.isFinite(x) ? x : NaN)) as unknown as Matrix;
  return m.every((x) => Number.isFinite(x)) ? m : undefined;
}

/** A size `{x, y}`; undefined unless both are finite. */
export function sizeOf(v: unknown): readonly [number, number] | undefined {
  if (!isRec(v)) return undefined;
  const x = v["x"], y = v["y"];
  return typeof x === "number" && typeof y === "number" && Number.isFinite(x) && Number.isFinite(y) ? [x, y] : undefined;
}

/** A colour `{r, g, b, a}` (components 0..1; a missing alpha is opaque). */
export function colorOf(v: unknown): DColor {
  const c = isRec(v) ? v : {};
  const q = (x: unknown, d: number): number => Math.min(1, Math.max(0, num(x, d)));
  return { r: q(c["r"], 0), g: q(c["g"], 0), b: q(c["b"], 0), a: q(c["a"], 1) };
}

/** A point `{x, y}`; the default when it is not one. */
export function vec(v: unknown, d: readonly [number, number] = [0, 0]): readonly [number, number] {
  return sizeOf(v) ?? d;
}

/** A node seen through its override rows: for each field the last layer that has it wins. */
export class View {
  constructor(readonly layers: readonly K[]) {}

  /** The value of a field, or undefined. */
  get(k: string): unknown {
    // Last layer first
    for (let i = this.layers.length - 1; i >= 0; i--) {
      const v = this.layers[i]?.[k];
      if (v !== undefined) return v;
    }
    return undefined;
  }

  num(k: string, d: number): number { return num(this.get(k), d); }
  str(k: string, d: string): string { return str(this.get(k), d); }
  bool(k: string, d: boolean): boolean { return bool(this.get(k), d); }
  list(k: string): readonly unknown[] { return arr(this.get(k)); }
  rec(k: string): K | undefined { const v = this.get(k); return isRec(v) ? v : undefined; }

  /** The index of the topmost layer that has the field, or -1. */
  top(k: string): number {
    for (let i = this.layers.length - 1; i >= 0; i--) if (this.layers[i]?.[k] !== undefined) return i;
    return -1;
  }

  /** This view with more rows on top. */
  with(rows: readonly K[]): View { return rows.length === 0 ? this : new View([...this.layers, ...rows]); }
}
