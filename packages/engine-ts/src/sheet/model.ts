// Internal sheet model produced by the XLSX/CSV readers.

import type { CellRange, StyleRecord } from "@viewdocs/core";
import type { XNode } from "../xml.js";

export type Raw = { t: "n"; v: number } | { t: "s"; v: string } | { t: "b"; v: boolean } | { t: "e"; v: string } | { t: "blank" };

export interface Cell { raw: Raw; style: number; formula?: string }

export interface CfRule {
  ranges: CellRange[];
  priority: number;
  kind: "cellIs" | "text" | "colorScale" | "dataBar" | "top10" | "aboveAverage" | "duplicates" | "uniques" | "blanks" | "notBlanks" | "errors" | "unsupported";
  operator?: string;
  formulas: string[];
  text?: string;
  colors?: string[];
  cfvo?: { type: string; val?: string }[];
  barColor?: string;
  rank?: number; bottom?: boolean; percent?: boolean; below?: boolean;
  dxf?: { fill?: string; color?: string; bold?: boolean; italic?: boolean };
  showValue: boolean;
}

export interface SheetModel {
  name: string;
  rows: Map<number, Map<number, Cell>>;
  rowIndex?: number[];
  rowHeights: Map<number, number>;   // px
  hiddenRows: Set<number>;
  colWidths: Map<number, number>;    // px
  hiddenCols: Set<number>;
  defaultColW: number;
  defaultRowH: number;
  merges: CellRange[];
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
  sparks: { kind: "line" | "column" | "winloss"; color: string; r: number; c: number; sheet?: string; range: CellRange }[];
}

export interface Anchor { from?: { c: number; r: number; co: number; ro: number }; to?: { c: number; r: number; co: number; ro: number }; ext?: { cx: number; cy: number }; pos?: { x: number; y: number } }
export type DrawingObj =
  | { kind: "image"; anchor: Anchor; mime: string; bytes: Uint8Array }
  | { kind: "chart"; anchor: Anchor; chart: XNode };

export interface WorkbookModel {
  sheets: { meta: { name: string; visible: "visible" | "hidden" | "veryHidden"; tabColor?: string }; model: SheetModel }[];
  styles: StyleRecord[];
  title?: string;
  author?: string;
  date1904: boolean;
  warnings: string[];
}
