export interface RunStyle {
  font: string; size: number; bold: boolean; italic: boolean; underline: boolean; strike: boolean;
  color?: string; highlight?: string; vert?: "sup" | "sub"; caps: boolean;
}

export type Inline =
  | { t: "text"; text: string; style: RunStyle; link?: string }
  | { t: "tab"; style: RunStyle }
  | { t: "br"; kind: "line" | "page" | "column"; style: RunStyle }
  | { t: "image"; w: number; h: number; mime: string; bytes: Uint8Array; link?: string }
  | { t: "field"; kind: "page" | "pages"; style: RunStyle }
  | { t: "fnref"; num: number; style: RunStyle };

export interface ParaProps {
  align: "left" | "center" | "right" | "justify";
  left: number; right: number; firstLine: number;
  before: number; after: number;
  lineMul: number; lineExact?: number; lineAtLeast?: number;
  keepNext: boolean; pageBreakBefore: boolean;
  shade?: string; heading?: number; label?: string; tabs: number[];
}

export interface Para { t: "p"; props: ParaProps; inlines: Inline[]; bookmarks: string[]; sectionEnd?: SectionProps }

export interface TableCell { span: number; vmerge?: "restart" | "cont"; shade?: string; blocks: Block[]; borders: boolean }
export interface TableRow { cells: TableCell[] }
export interface Table { t: "tbl"; grid: number[]; rows: TableRow[]; borders: boolean }
export type Block = Para | Table;

export interface SectionProps {
  w: number; h: number; top: number; bottom: number; left: number; right: number; continuous: boolean;
  header?: Block[]; footer?: Block[]; firstHeader?: Block[]; firstFooter?: Block[];
  titlePg?: boolean; headerDist?: number; footerDist?: number;
}

export interface WordModel {
  blocks: Block[];
  finalSection: SectionProps;
  title?: string; author?: string;
  /** Footnote bodies keyed by their display number (1-based, in reference order). */
  footnotes: Map<number, Block[]>;
  warnings: string[];
  fonts: Set<string>;
}
