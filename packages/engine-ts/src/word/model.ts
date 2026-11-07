// Word document model shared by every Word-kind reader (docx, doc, rtf, odt, html, md, txt).
// Engine: $WORDCRAFT doc (pure-data model), reduced to what the TS layout draws.

import type { FontFile, LinkRegion, TextRun, WordView } from "@viewdocs/core";
import type { FontSpec, SceneItem } from "../scene/scene.js";
import type { HyphenSettings, Hyphenator } from "./hyphenate.js";

/** Text measurement the layout (and vector drawings with text) need: the font database's metrics. */
export interface Measurer {
  measure(text: string, font: FontSpec): number;
  edges(text: string, font: FontSpec): number[];
  vertical(font: FontSpec): { readonly ascent: number; readonly descent: number; readonly lineGap: number };
}

/** A vector object drawn at the origin: primitives plus the text runs and links it placed (for the text and link layers). */
export interface VectorResult { readonly items: readonly SceneItem[]; readonly runs?: readonly TextRun[]; readonly links?: readonly LinkRegion[] }

/** Where an object is drawn: the page (0-based), the page count (live fields) and the view (markup, field codes). */
export interface DrawAt {
  readonly page: number; readonly pages: number; readonly view: WordView;
  /** The page's number as PAGE shows it. */
  readonly pageText?: string;
  /** The document's hyphenation, for text boxes laid out inside the page (shares the parsed patterns). */
  readonly hyph?: { readonly settings: HyphenSettings; readonly hyphenator: Hyphenator };
}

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
  /** Text past the box's edges is cut off (Word clips a text box unless it grows to fit its text). */
  readonly clip?: boolean;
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
  /** Underline look other than single (w:u val) and colour (w:u color), when the run is underlined. */
  readonly underlineStyle?: "words" | "double" | "thick" | "dotted" | "dashed" | "wavy";
  readonly underlineColor?: string;
  /** Language of the text (w:lang, e.g. "en-US"): chooses the hyphenation patterns. */
  readonly lang?: string;
  /** Small capitals (w:smallCaps): lower-case letters drawn as smaller capitals. */
  readonly smallCaps?: boolean;
  /** Extra space after every character in points (w:spacing; negative condenses). */
  readonly spacing?: number;
  /** Horizontal scale of the characters (w:w, 1 = 100 %). */
  readonly scale?: number;
  /** Baseline shift in points, positive raises (w:position). */
  readonly raise?: number;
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
  | { readonly t: "image"; readonly w: number; readonly h: number; readonly mime: string; readonly bytes: Uint8Array; readonly link?: string; readonly float?: FloatPos; readonly crop?: { readonly l: number; readonly t: number; readonly r: number; readonly b: number }; readonly flipH?: boolean; readonly flipV?: boolean }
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
  | { readonly t: "noteref"; readonly num: number; readonly kind: "foot" | "end"; readonly style: RunStyle }
  /** A horizontal rule (VML o:hr): `pct` of the text width, `h` points tall, aligned on its line. */
  | { readonly t: "rule"; readonly pct: number; readonly h: number; readonly color: string; readonly align: "left" | "center" | "right" };

/** A tab stop. */
export interface TabStop { readonly pos: number; readonly align: "left" | "center" | "right" | "decimal"; readonly leader: "none" | "dot" | "hyphen" | "underscore" | "middleDot" }
/** A border line: colour, width in points, and its style (single when absent). */
export interface BorderLine { readonly color: string; readonly width: number; readonly style?: "double" | "dashed" | "dotted" }

/** Paragraph formatting after style resolution (points). */
export interface ParaProps {
  readonly align: "left" | "center" | "right" | "justify";
  readonly left: number; readonly right: number; readonly firstLine: number;
  readonly before: number; readonly after: number;
  readonly lineMul: number; readonly lineExact?: number; readonly lineAtLeast?: number;
  readonly keepNext: boolean; readonly keepLines: boolean; readonly pageBreakBefore: boolean; readonly widowControl: boolean;
  readonly shade?: string; readonly heading?: number; readonly label?: string;
  readonly tabs: readonly TabStop[];
  readonly borders?: { readonly top?: BorderLine; readonly bottom?: BorderLine; readonly left?: BorderLine; readonly right?: BorderLine; readonly between?: BorderLine };
  /** Position in a run of consecutive paragraphs with the same borders, which Word draws as one box. */
  readonly borderGroup?: { readonly first: boolean; readonly last: boolean };
  /** Run formatting of the list label (the level's w:rPr over the paragraph mark), when it differs from the text. */
  readonly labelStyle?: RunStyle;
  /** What follows the list label (w:suff): a tab (default), a space or nothing. */
  readonly labelSuffix?: "tab" | "space" | "nothing";
  /** The paragraph's lines are skipped by line numbering (w:suppressLineNumbers). */
  readonly suppressLineNumbers?: boolean;
  /** Automatic space before/after (w:beforeAutospacing / w:afterAutospacing, HTML-style 14 pt); the reader resolves it. */
  readonly beforeAuto?: boolean; readonly afterAuto?: boolean;
  /** The paragraph sits in a positioned text frame (consecutive paragraphs with the same frame share it). */
  readonly frame?: Frame;
  /** False when the paragraph ignores the section's document grid (w:snapToGrid w:val="0"). */
  readonly snapToGrid?: boolean;
  /** Never hyphenated automatically (w:suppressAutoHyphens). */
  readonly noHyphens?: boolean;
  /** Right-to-left paragraph (w:bidi): lines start at the right and are reordered by the bidi algorithm. */
  readonly bidi?: boolean;
  /** Id of the paragraph's style (docx): what "the same style" means for contextual spacing. */
  readonly style?: string;
  /** Spacing between this paragraph and a neighbour of the same style is dropped (w:contextualSpacing); the reader applies it. */
  readonly contextual?: boolean;
}

/** A paragraph. */
export interface Para { readonly t: "p"; readonly props: ParaProps; readonly inlines: readonly Inline[]; readonly bookmarks: readonly string[]; readonly sectionEnd?: SectionProps }

/** The border line on each edge of a cell, resolved from the table, its style and the cell (absent = no line). */
export interface CellEdges { readonly top?: BorderLine; readonly bottom?: BorderLine; readonly left?: BorderLine; readonly right?: BorderLine }
/** Space between a cell's edges and its content, in points. */
export interface CellMargins { readonly l: number; readonly t: number; readonly r: number; readonly b: number }
/**
 * A table cell. `borders` is the simple on/off grid of readers without per-edge borders; `edges`, when present, wins.
 * Without `margins` the layout uses its default padding.
 */
export interface TableCell {
  readonly span: number; readonly vmerge?: "restart" | "cont"; readonly shade?: string; readonly blocks: readonly Block[]; readonly borders: boolean;
  readonly edges?: CellEdges; readonly margins?: CellMargins; readonly vAlign?: "center" | "bottom";
}
/** A table row; `header` rows repeat at the top of every page the table continues on; `exact` fixes the height. */
export interface TableRow { readonly cells: readonly TableCell[]; readonly header: boolean; readonly cantSplit: boolean; readonly height?: number; readonly exact?: boolean }
/** A table; `align` places it within the text width; `float` positions a floating table (w:tblpPr). */
export interface Table { readonly t: "tbl"; readonly grid: readonly number[]; readonly rows: readonly TableRow[]; readonly borders: boolean; readonly indent: number; readonly align?: "center" | "right"; readonly float?: FloatPos }

/** A text frame (w:framePr): its position, stated width and height (points) and whether the height is exact. */
export interface Frame { readonly key: string; readonly float: FloatPos; readonly w?: number; readonly h?: number; readonly exact: boolean }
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
  /** Header and footer of even pages, used when the document has different odd and even pages. */
  readonly evenHeader?: readonly Block[]; readonly evenFooter?: readonly Block[];
  /** Line pitch of the document grid (w:docGrid type lines/linesAndChars/snapToChars), in points; lines snap to it. */
  readonly linePitch?: number;
  /** Page numbering (w:pgNumType): the number of the section's first page and the number format. */
  readonly pageStart?: number; readonly pageFormat?: string;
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
  /** Even pages use the sections' even headers and footers (w:evenAndOddHeaders in the settings). */
  readonly evenAndOdd?: boolean;
  /** The body (not a header or footer) shows the page count, which is known only after pagination. */
  readonly bodyPageCount?: boolean;
  /** Automatic hyphenation settings (w:autoHyphenation and its zone, capitals and limit). */
  readonly hyphenation?: HyphenSettings;
  /** Page colour (w:background), drawn under every page. */
  readonly background?: string;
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
