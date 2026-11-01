// On-request recalculation (GridCraft calc::recalc_all). Off by default (convention §11.4); runs under a deadline.

import { setCell, type Cell, type Raw, type SheetModel, type WorkbookModel } from "../model.js";
import { parseFormula, type Node } from "./ast.js";
import { cells, evaluate, rawToScalar, scalar, type EvalCtx } from "./eval.js";
import { FUNCTIONS } from "./functions.js";
import { FErr, isMatrix, isRange, type Scalar, type Value } from "./value.js";

/** Largest spill a formula may produce (cells); larger results show #SPILL! instead of allocating. */
const MAX_SPILL = 100_000;
/** Excel's grid size. */
const MAX_ROW = 1_048_575, MAX_COL = 16_383;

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

/** Removes the cells a previous recalculation spilled, so this pass starts from the file's own cells. */
function clearSpills(m: SheetModel): void {
  for (const row of m.rows.values()) for (const [c, cell] of row) if (cell.spillOf) row.delete(c);
}

/**
 * Writes an array result: the top-left value into the formula cell, the rest into the cells to the right and below
 * (dynamic-array spill). Occupied cells, the grid edge or an oversized result block it with #SPILL!.
 * Engine: $GRIDCRAFT calc dynamic arrays (spill range, #SPILL!).
 */
function spill(m: SheetModel, r: number, c: number, cell: Cell, grid: readonly (readonly Scalar[])[]): void {
  const rows = grid.length, cols = Math.max(0, ...grid.map((g) => g.length));
  // Size and grid-edge checks before touching any cell
  if (rows * cols > MAX_SPILL || r + rows - 1 > MAX_ROW || c + cols - 1 > MAX_COL) { cell.raw = { t: "e", v: "#SPILL!" }; return; }
  for (let i = 0; i < rows; i++) for (let j = 0; j < cols; j++) {
    if (i === 0 && j === 0) continue;
    const other = m.rows.get(r + i)?.get(c + j);
    // Anything with content that this formula did not spill blocks the whole result
    if (other && !other.spillOf && (other.formula || other.raw.t !== "blank")) { cell.raw = { t: "e", v: "#SPILL!" }; return; }
  }
  cell.raw = toRaw(grid[0]?.[0]);
  for (let i = 0; i < rows; i++) for (let j = 0; j < cols; j++) {
    if (i === 0 && j === 0) continue;
    // Spilled cells keep the style of a styled blank already there
    const style = m.rows.get(r + i)?.get(c + j)?.style ?? cell.style;
    setCell(m, r + i, c + j, { raw: toRaw(grid[i]?.[j]), style, spillOf: cell });
  }
}

/** True when a value is an array or a reference to more than one cell (it spills). */
function isMulti(v: Value): boolean {
  if (isMatrix(v)) return v.rows.length > 1 || (v.rows[0]?.length ?? 0) > 1;
  return isRange(v) && (v.r1 > v.r0 || v.c1 > v.c0);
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
    // Array results spill into the neighbouring cells; single values are stored in the cell
    const v = evaluate(ast, ctx);
    const model = sheetOf(wb, sheet);
    if (model && isMulti(v)) spill(model, r, c, cell, cells(ctx, v));
    else cell.raw = toRaw(scalar(ctx, v));
    // A recalculated value replaces any stored display text
    delete cell.display;
    state.set(cell, "done");
    count++;
  };
  // Row-major order keeps recursion shallow for the common "depends on cells above" pattern
  // Walk every formula cell in row-major order (optionally only one sheet)
  for (const { model } of wb.sheets) if (onlySheet === undefined || model.name === onlySheet) clearSpills(model);
  for (const { model } of wb.sheets) {
    if (onlySheet !== undefined && model.name !== onlySheet) continue;
    for (const r of [...model.rows.keys()].sort((a, b) => a - b)) {
      const row = model.rows.get(r)!;
      for (const c of [...row.keys()].sort((a, b) => a - b)) { const cell = row.get(c)!; if (cell.formula) compute(model.name, r, c, cell, 0); }
    }
  }
  return count;
}

