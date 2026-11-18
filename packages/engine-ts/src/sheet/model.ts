// Internal workbook model produced by every sheet reader (xlsx, xlsb, xls, ods, csv).
// Engine: $GRIDCRAFT model (Workbook, Sheet, Cell) reduced to what a viewer shows.

import type { StyleRecord } from "@viewdocs/core";
import type { XNode } from "../package/xml.js";
import type { ShapeSpec } from "./shapes.js";

/** An inclusive cell range (0-based). */
export interface Rng { readonly r0: number; readonly c0: number; readonly r1: number; readonly c1: number }

/** A cell value: the constant, or the cached result of its formula. */
export type Raw = { t: "n"; v: number } | { t: "s"; v: string } | { t: "b"; v: boolean } | { t: "e"; v: string } | { t: "blank" };

/** A cell: value, style id, and the formula text (shared formulas are expanded to their own text). */
/** A cell: value, style id, formula text, and (ODS) the producer's display text when no Excel format exists. */
export interface Cell {
  raw: Raw; style: number; formula?: string; display?: string;
  /** Set on cells filled by a dynamic-array formula's spill (recalculation only); points at the formula cell. */
  spillOf?: Cell;
}

/** A conditional-format rule (GridCraft engine/cf.rs kinds). */
export interface CfRule {
  readonly ranges: readonly Rng[];
  readonly priority: number;
  readonly kind: "cellIs" | "text" | "colorScale" | "dataBar" | "iconSet" | "top10" | "aboveAverage" | "duplicates" | "uniques" | "blanks" | "notBlanks" | "errors" | "noErrors" | "expression" | "unsupported";
  readonly operator?: string;
  readonly formulas: readonly string[];
  readonly text?: string;
  readonly colors?: readonly string[];
  readonly cfvo?: readonly { readonly type: string; readonly val?: string; readonly gte?: boolean }[];
  readonly barColor?: string;
  readonly iconSet?: string;
  readonly reverse?: boolean;
  readonly rank?: number; readonly bottom?: boolean; readonly percent?: boolean; readonly below?: boolean;
  readonly dxf?: { readonly fill?: string; readonly color?: string; readonly bold?: boolean; readonly italic?: boolean };
  readonly showValue: boolean;
}

/** Drawing anchor (EMU offsets inside cells, or absolute). */
export interface Anchor { from?: { c: number; r: number; co: number; ro: number } | undefined; to?: { c: number; r: number; co: number; ro: number } | undefined; ext?: { cx: number; cy: number }; pos?: { x: number; y: number } }
/** A picture, chart or group of shapes (text boxes, arrows, callouts, connectors) anchored on the sheet. */
export type DrawingObj =
  | { readonly kind: "image"; readonly anchor: Anchor; readonly mime: string; readonly bytes: Uint8Array }
  | { readonly kind: "shape"; readonly anchor: Anchor; readonly shapes: readonly ShapeSpec[] }
  | { readonly kind: "chart"; readonly anchor: Anchor; readonly chart: XNode };

/** One worksheet. Geometry is stored sparsely in CSS px (only non-default rows/columns). */
export interface SheetModel {
  name: string;
  rows: Map<number, Map<number, Cell>>;
  rowHeights: Map<number, number>;
  hiddenRows: Set<number>;
  colWidths: Map<number, number>;
  hiddenCols: Set<number>;
  defaultColW: number;
  defaultRowH: number;
  merges: Rng[];
  freeze?: { rows: number; cols: number };
  showGridlines: boolean;
  showHeadings: boolean;
  rtl: boolean;
  zoom: number;
  links: { r: number; c: number; target: string; internal: boolean; tooltip?: string }[];
  comments: { r: number; c: number; author?: string; text: string }[];
  cf: CfRule[];
  maxRow: number;
  maxCol: number;
  drawings: DrawingObj[];
  sparks: { kind: "line" | "column" | "winloss"; color: string; r: number; c: number; sheet?: string | undefined; range: Rng }[];
  tables: { name: string; range: Rng; headerRow: boolean; style?: string }[];
  autoFilter?: Rng;
  rowLevels: Map<number, { level: number; collapsed: boolean }>;
  colLevels: Map<number, { level: number; collapsed: boolean }>;
}

/** A workbook. */
export interface WorkbookModel {
  sheets: { meta: { name: string; visibility: "visible" | "hidden" | "veryHidden"; tabColor?: string }; model: SheetModel }[];
  styles: StyleRecord[];
  /** Defined names → reference text ("Sheet1!$A$1:$B$4"), sheet-scoped names prefixed "Sheet!Name". */
  names: Map<string, string>;
  title?: string;
  author?: string;
  date1904: boolean;
  warnings: Map<string, number>;
  sourceFormat: string;
  /** The file was password-protected and decrypted by its own reader (legacy formats). */
  encrypted?: boolean;
}

/** An empty sheet with Excel defaults (64 × 20 px cells). */
export function emptySheet(name: string): SheetModel {
  // An empty sheet with Excel defaults (gridlines and headings on, 100% zoom)
  return {
    name, rows: new Map(), rowHeights: new Map(), hiddenRows: new Set(), colWidths: new Map(), hiddenCols: new Set(), defaultColW: 64, defaultRowH: 20,
    merges: [], showGridlines: true, showHeadings: true, rtl: false, zoom: 1, links: [], comments: [], cf: [], maxRow: -1, maxCol: -1,
    drawings: [], sparks: [], tables: [], rowLevels: new Map(), colLevels: new Map(),
  };
}

/** Stores a cell and grows the used area (blank, unstyled cells are not stored). */
export function setCell(m: SheetModel, r: number, c: number, cell: Cell): void {
  if (cell.raw.t === "blank" && cell.style === 0 && !cell.formula) return;
  let row = m.rows.get(r);
  if (!row) { row = new Map(); m.rows.set(r, row); }
  row.set(c, cell);
  // Only cells with content count toward the used area (styled blanks do not)
  if (cell.raw.t !== "blank" || cell.formula) { if (r > m.maxRow) m.maxRow = r; if (c > m.maxCol) m.maxCol = c; }
}

/** The default style (Calibri 11, General). */
export const BASE_STYLE: StyleRecord = {
  font: { name: "Calibri", size: 11, bold: false, italic: false, underline: "none", strike: false, color: "#000000" },
  borders: {}, align: { h: "general", v: "bottom", wrap: false, shrink: false, indent: 0, rotation: 0 }, numFmt: "General",
};
