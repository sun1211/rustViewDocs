// Sheet-kind data types (GridCraft `Workbook`, `Sheet`, display + conditional look). Sheet geometry is in CSS px.

import type { Drawing } from "./draw.js";
import type { RectCss } from "./units.js";

/** A sheet tab. Names are document content (not translated, not logged). */
export interface SheetSummary { readonly name: string; readonly visibility: "visible" | "hidden" | "veryHidden"; readonly tabColor?: string }

/** One border edge. */
export interface BorderEdge { readonly style: string; readonly color: string }

/** A deduplicated cell style; cells reference it by id. */
export interface StyleRecord {
  readonly font: { readonly name: string; readonly size: number; readonly bold: boolean; readonly italic: boolean; readonly underline: string; readonly strike: boolean; readonly color: string };
  readonly fill?: string;
  readonly borders: { readonly left?: BorderEdge; readonly right?: BorderEdge; readonly top?: BorderEdge; readonly bottom?: BorderEdge };
  readonly align: { readonly h: string; readonly v: string; readonly wrap: boolean; readonly shrink: boolean; readonly indent: number; readonly rotation: number };
  readonly numFmt: string;
}

/** An inclusive range of cell indices (0-based rows and columns). */
export interface CellRange { readonly firstRow: number; readonly firstCol: number; readonly lastRow: number; readonly lastCol: number }

/** Sheet geometry in CSS px; arrays cover the used area, beyond it the defaults apply. */
export interface SheetGeometry {
  readonly colWidthsCss: Float32Array;
  readonly rowHeightsCss: Float32Array;
  readonly defaultColWidthCss: number;
  readonly defaultRowHeightCss: number;
  readonly hiddenCols: readonly number[];
  readonly hiddenRows: readonly number[];
  readonly freeze?: { readonly rows: number; readonly cols: number };
  readonly merges: readonly CellRange[];
  readonly showGridlines: boolean;
  readonly showHeadings: boolean;
  readonly rightToLeft: boolean;
  readonly zoom: number;
  /** Used area (rows and columns that hold content). */
  readonly usedRows: number;
  readonly usedCols: number;
}

/** Conditional-format look for one cell (GridCraft `CfLook`). */
export interface CfLook {
  readonly fill?: string;
  readonly fontColor?: string;
  readonly bold?: boolean;
  readonly italic?: boolean;
  readonly scaleFill?: string;
  readonly bar?: { readonly frac: number; readonly color: string; readonly gradient: boolean };
  readonly icon?: { readonly set: string; readonly index: number };
  readonly hideValue?: boolean;
}

/** What the painter needs for one non-empty (or styled) cell. */
export interface CellView {
  readonly row: number;
  readonly col: number;
  /** Display text after number formatting. */
  readonly text: string;
  /** Right-align by default (numbers and dates). */
  readonly numeric: boolean;
  /** Number-format colour such as [Red]. */
  readonly color?: string;
  readonly styleId: number;
  readonly cf?: CfLook;
  readonly error?: string;
}

/** Read-only details of one cell. */
export interface CellInfo { readonly formula?: string; readonly raw: string; readonly text: string; readonly note?: string }

/** Objects anchored on a sheet. */
export interface SheetObjects {
  readonly charts: readonly { readonly rect: RectCss; readonly title?: string; readonly drawing: Drawing }[];
  readonly images: readonly { readonly rect: RectCss; readonly mime: string; readonly bytes: Uint8Array }[];
  readonly comments: readonly { readonly row: number; readonly col: number; readonly author?: string; readonly text: string }[];
  readonly links: readonly { readonly row: number; readonly col: number; readonly target: string; readonly internal: boolean; readonly tooltip?: string }[];
  readonly sparklines: readonly { readonly row: number; readonly col: number; readonly kind: "line" | "column" | "winloss"; readonly values: readonly number[]; readonly color: string }[];
  readonly tables: readonly { readonly name: string; readonly range: CellRange; readonly headerRow: boolean; readonly style?: string }[];
  readonly autoFilters: readonly CellRange[];
  /** Outline levels per row/column index (only grouped lines are listed). */
  readonly outline: { readonly rows: readonly { readonly index: number; readonly level: number; readonly collapsed: boolean }[]; readonly cols: readonly { readonly index: number; readonly level: number; readonly collapsed: boolean }[] };
}
