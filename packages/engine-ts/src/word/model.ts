// Word document model shared by every Word-kind reader (docx, doc, rtf, odt, html, md, txt).
// Engine: $WORDCRAFT doc (pure-data model), reduced to what the TS layout draws.

import type { FontFile, LinkRegion, TextRun, WordView } from "@viewdocs/core";
import type { FontSpec, SceneItem } from "../scene/scene.js";

/** Text measurement the layout (and vector drawings with text) need: the font database's metrics. */
export interface Measurer {
  measure(text: string, font: FontSpec): number;
  edges(text: string, font: FontSpec): number[];
  vertical(font: FontSpec): { readonly ascent: number; readonly descent: number; readonly lineGap: number };
}

/** A vector object drawn at the origin: primitives plus the text runs and links it placed (for the text and link layers). */
export interface VectorResult { readonly items: readonly SceneItem[]; readonly runs?: readonly TextRun[]; readonly links?: readonly LinkRegion[] }

/** Where an object is drawn: the page (0-based), the page count (live fields) and the view (markup, field codes). */
export interface DrawAt { readonly page: number; readonly pages: number; readonly view: WordView }

/** Draws a vector object (chart, SmartArt, shapes and text boxes) into its w × h box at the origin, in points. */
export type VectorDraw = (m: Measurer, at?: DrawAt) => VectorResult;

/** How a text box places its text: insets (points), vertical anchor, wrapping, default colour and autofit shrink. */
export interface TextBody {
  readonly inset: { readonly l: number; readonly t: number; readonly r: number; readonly b: number };
  readonly anchor: "t" | "ctr" | "b";
  /** False for wrap="none": lines are not broken at the box width. */
  readonly wrap: boolean;
  /** Text colour for runs that have none (a shape style's font reference, e.g. white on a dark fill). */
  readonly color?: string;
  /** Autofit (normAutofit): font scale and line-spacing reduction Word stored after shrinking the text to fit. */
  readonly shrink?: { readonly fontScale: number; readonly lineReduction: number };
}

/** Character formatting after style resolution. */
export interface RunStyle {
  readonly font: string; readonly size: number; readonly bold: boolean; readonly italic: boolean;
  readonly underline: boolean; readonly strike: boolean; readonly caps: boolean;
  readonly color?: string; readonly highlight?: string; readonly vert?: "sup" | "sub";
  /** Tracked change this run belongs to (shown only with markup on). */
  readonly revision?: "ins" | "del";
  /** Comment id whose range covers this run. */
  readonly comment?: number;
}

/** Position of a floating (anchored) picture. */
export interface FloatPos {
  readonly relH: "page" | "margin" | "column" | "paragraph" | "character";
  readonly relV: "page" | "margin" | "paragraph" | "line";
  readonly x: number; readonly y: number;
  readonly alignH?: "left" | "center" | "right";
  readonly alignV?: "top" | "center" | "bottom";
  readonly behind: boolean;
  /** Text wraps around the object's box (square, tight and through wrapping); absent = text runs over or under it. */
  readonly wrap?: { readonly left: number; readonly right: number; readonly top: number; readonly bottom: number };
}

/** Inline content of a paragraph. */
export type Inline =
  | { readonly t: "text"; readonly text: string; readonly style: RunStyle; readonly link?: string }
  | { readonly t: "tab"; readonly style: RunStyle }
  | { readonly t: "br"; readonly kind: "line" | "page" | "column"; readonly style: RunStyle }
  | { readonly t: "image"; readonly w: number; readonly h: number; readonly mime: string; readonly bytes: Uint8Array; readonly link?: string; readonly float?: FloatPos; readonly crop?: { readonly l: number; readonly t: number; readonly r: number; readonly b: number } }
  /** A chart or SmartArt drawn from vector primitives (positioned like a picture). */
  | {
      readonly t: "vector"; readonly w: number; readonly h: number; readonly draw: VectorDraw; readonly link?: string; readonly float?: FloatPos;
      /**
       * Size known only with font metrics (drop caps, equations): measured when the layout places the object; dx shifts
       * it, descent is the part below the baseline (equations).
       */
      readonly fit?: (m: Measurer) => { readonly w: number; readonly h: number; readonly dx?: number; readonly descent?: number };
      /** A display equation: alone on its line, aligned within the text width. */
      readonly display?: "left" | "center" | "right";
    }
  /** Field start: `live` fields (PAGE/NUMPAGES) have no stored result. */
  | { readonly t: "field-begin"; readonly instr: string; readonly live?: "page" | "pages"; readonly style: RunStyle }
  | { readonly t: "field-end" }
  | { readonly t: "noteref"; readonly num: number; readonly kind: "foot" | "end"; readonly style: RunStyle };

/** A tab stop. */
export interface TabStop { readonly pos: number; readonly align: "left" | "center" | "right" | "decimal"; readonly leader: "none" | "dot" | "hyphen" | "underscore" | "middleDot" }
/** A border line. */
export interface BorderLine { readonly color: string; readonly width: number }

/** Paragraph formatting after style resolution (points). */
export interface ParaProps {
  readonly align: "left" | "center" | "right" | "justify";
  readonly left: number; readonly right: number; readonly firstLine: number;
  readonly before: number; readonly after: number;
  readonly lineMul: number; readonly lineExact?: number; readonly lineAtLeast?: number;
  readonly keepNext: boolean; readonly keepLines: boolean; readonly pageBreakBefore: boolean; readonly widowControl: boolean;
  readonly shade?: string; readonly heading?: number; readonly label?: string;
  readonly tabs: readonly TabStop[];
  readonly borders?: { readonly top?: BorderLine; readonly bottom?: BorderLine; readonly left?: BorderLine; readonly right?: BorderLine };
  /** The paragraph's lines are skipped by line numbering (w:suppressLineNumbers). */
  readonly suppressLineNumbers?: boolean;
  /** Right-to-left paragraph (w:bidi): lines start at the right and are reordered by the bidi algorithm. */
  readonly bidi?: boolean;
  /** Id of the paragraph's style (docx): what "the same style" means for contextual spacing. */
  readonly style?: string;
  /** Spacing between this paragraph and a neighbour of the same style is dropped (w:contextualSpacing); the reader applies it. */
  readonly contextual?: boolean;
}

/** A paragraph. */
export interface Para { readonly t: "p"; readonly props: ParaProps; readonly inlines: readonly Inline[]; readonly bookmarks: readonly string[]; readonly sectionEnd?: SectionProps }

/** A table cell. */
export interface TableCell { readonly span: number; readonly vmerge?: "restart" | "cont"; readonly shade?: string; readonly blocks: readonly Block[]; readonly borders: boolean }
/** A table row; `header` rows repeat at the top of every page the table continues on. */
export interface TableRow { readonly cells: readonly TableCell[]; readonly header: boolean; readonly cantSplit: boolean; readonly height?: number }
/** A table. */
export interface Table { readonly t: "tbl"; readonly grid: readonly number[]; readonly rows: readonly TableRow[]; readonly borders: boolean; readonly indent: number }
/** A block. */
export type Block = Para | Table;

/** Page setup of a section. */
export interface SectionProps {
  readonly w: number; readonly h: number; readonly top: number; readonly bottom: number; readonly left: number; readonly right: number;
  readonly continuous: boolean;
  readonly columns: { readonly count: number; readonly space: number };
  readonly header?: readonly Block[]; readonly footer?: readonly Block[];
  readonly firstHeader?: readonly Block[]; readonly firstFooter?: readonly Block[];
  readonly titlePg?: boolean; readonly headerDist?: number; readonly footerDist?: number;
  /** Page borders: per edge a line and its distance (points) from the page edge or from the text. */
  readonly pageBorders?: PageBorders;
  /** Line numbering (w:lnNumType): every `countBy`-th line numbered in the left margin. */
  readonly lineNumbers?: LineNumbering;
}

/** Line numbering of a section: first number, step, distance from the text (points) and when it restarts. */
export interface LineNumbering { readonly start: number; readonly countBy: number; readonly distance: number; readonly restart: "page" | "section" | "continuous" }

/** A text watermark: its text, font, colour, whether it runs diagonally, its opacity and optional box (points). */
export interface Watermark { readonly text: string; readonly font: string; readonly color: string; readonly diagonal: boolean; readonly opacity: number; readonly size?: readonly [number, number] }

/** One page-border edge: the line and its distance in points. */
export interface PageBorderEdge { readonly line: BorderLine; readonly space: number }
/** Page borders of a section (w:pgBorders). */
export interface PageBorders {
  readonly offsetFrom: "page" | "text";
  readonly top?: PageBorderEdge; readonly bottom?: PageBorderEdge; readonly left?: PageBorderEdge; readonly right?: PageBorderEdge;
}

/** A complete Word document. */
export interface WordModel {
  readonly blocks: readonly Block[];
  readonly finalSection: SectionProps;
  readonly footnotes: ReadonlyMap<number, readonly Block[]>;
  readonly endnotes: ReadonlyMap<number, readonly Block[]>;
  readonly comments: ReadonlyMap<number, { readonly author?: string; readonly text: string }>;
  readonly title?: string;
  readonly author?: string;
  /** Warning codes with counts (keys of core `WarningCode`). */
  readonly warnings: ReadonlyMap<string, number>;
  /** Font families the document asks for. */
  readonly fonts: ReadonlySet<string>;
  readonly sourceFormat: string;
  /** The file was password-protected and decrypted by its own reader (legacy formats). */
  readonly encrypted?: boolean;
  /** Word's text watermark (Design › Watermark), drawn behind every page. */
  readonly watermark?: Watermark;
  /** Fonts embedded in the document (de-obfuscated), loaded for this document only. */
  readonly embeddedFonts?: readonly FontFile[];
}

/** Default page: US Letter with one-inch margins. */
export const DEFAULT_SECTION: SectionProps = { w: 612, h: 792, top: 72, bottom: 72, left: 72, right: 72, continuous: false, columns: { count: 1, space: 36 } };

/** Default character style. */
export const DEFAULT_RUN: RunStyle = { font: "Calibri", size: 11, bold: false, italic: false, underline: false, strike: false, caps: false };

/** Default paragraph style. */
export const DEFAULT_PARA: ParaProps = { align: "left", left: 0, right: 0, firstLine: 0, before: 0, after: 0, lineMul: 1, keepNext: false, keepLines: false, pageBreakBefore: false, widowControl: true, tabs: [] };

/** A simple paragraph (used by the plain-text, Markdown, HTML, RTF, ODT and DOC readers). */
export function para(inlines: readonly Inline[], props: Partial<ParaProps> = {}): Para {
  return { t: "p", props: { ...DEFAULT_PARA, ...props }, inlines, bookmarks: [] };
}
