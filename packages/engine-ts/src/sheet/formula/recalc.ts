// On-request recalculation (GridCraft calc::recalc_all). Off by default (convention §11.4); runs under a deadline.

import type { Cell, Raw, WorkbookModel } from "../model.js";
import { parseFormula, type Node } from "./ast.js";
import { evaluate, rawToScalar, scalar, type EvalCtx } from "./eval.js";
import { FUNCTIONS } from "./functions.js";
import { FErr, type Scalar } from "./value.js";

/** The sheet model by name (case-insensitive). */
function sheetOf(wb: WorkbookModel, name: string): WorkbookModel["sheets"][number]["model"] | undefined {
  const lower = name.toLowerCase();
  return wb.sheets.find((s) => s.model.name.toLowerCase() === lower)?.model;
}

/** Scalar → stored raw value. */
function toRaw(v: Scalar): Raw {
  // A formula's scalar result becomes the stored raw value; infinities are #NUM!
  if (v === undefined) return { t: "n", v: 0 };
  if (v instanceof FErr) return { t: "e", v: v.code };
  if (typeof v === "number") return Number.isFinite(v) ? { t: "n", v } : { t: "e", v: "#NUM!" };
  if (typeof v === "boolean") return { t: "b", v };
  return { t: "s", v };
}

/** Recalculates every formula in the workbook (or one sheet), writing results back as cached values. */
export function recalcWorkbook(wb: WorkbookModel, onlySheet: string | undefined, now: () => number, shouldStop: () => boolean): number {
  // Parsed formulas and evaluation state are tracked per cell
  const asts = new Map<Cell, Node | undefined>();
  const state = new Map<Cell, "busy" | "done">();
  let count = 0, steps = 0;
  const astOf = (c: Cell): Node | undefined => {
    if (!asts.has(c)) { try { asts.set(c, c.formula ? parseFormula(c.formula) : undefined); } catch { asts.set(c, undefined); } }
    return asts.get(c);
  };
  // Lazy evaluation: a formula reads other formulas recursively; cycles read the old cached value
  const compute = (sheet: string, r: number, c: number, cell: Cell, depth: number): void => {
    // Each cell evaluates once; a cell met while busy is a cycle and keeps its cached value
    if (state.get(cell) === "done" || state.get(cell) === "busy") return;
    const ast = astOf(cell);
    if (!ast) { state.set(cell, "done"); return; }
    state.set(cell, "busy");
    if (++steps % 1000 === 0 && shouldStop()) throw new Error("recalc stopped");
    const ctx: EvalCtx = {
      wb, sheet, row: r, col: c, now, fns: FUNCTIONS,
      cell: (s, rr, cc) => {
        const m = sheetOf(wb, s);
        const target = m?.rows.get(rr)?.get(cc);
        if (!target) return undefined;
        // Deep dependency chains fall back to cached values instead of overflowing the stack
        if (target.formula && depth < 400) compute(m!.name, rr, cc, target, depth + 1);
        return rawToScalar(target.raw);
      },
    };
    cell.raw = toRaw(scalar(ctx, evaluate(ast, ctx)));
    // A recalculated value replaces any stored display text
    delete cell.display;
    state.set(cell, "done");
    count++;
  };
  // Row-major order keeps recursion shallow for the common "depends on cells above" pattern
  // Walk every formula cell in row-major order (optionally only one sheet)
  for (const { model } of wb.sheets) {
    if (onlySheet !== undefined && model.name !== onlySheet) continue;
    for (const r of [...model.rows.keys()].sort((a, b) => a - b)) {
      const row = model.rows.get(r)!;
      for (const c of [...row.keys()].sort((a, b) => a - b)) { const cell = row.get(c)!; if (cell.formula) compute(model.name, r, c, cell, 0); }
    }
  }
  return count;
}

