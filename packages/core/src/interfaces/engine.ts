// The engine contract (Word §6, Deck §8, Grid §6 of the research docs).
// Implemented by engine-ts (pure TS) and later by the Rust adapters (wasm, napi, mobile).

import type { DocumentInfo, DocumentKind, FindHit, LinkRef, OpenLimits, OutlineItem, Rect, Size, TextRun } from "../domain/models.js";
import type { Scene } from "../domain/scene.js";

export type Maybe<T> = T | Promise<T>;
export type Bitmap = { width: number; height: number; rgba: Uint8Array };

export interface OpenRequest {
  name: string;
  bytes: Uint8Array;
  password?: string;
  limits?: Partial<OpenLimits>;
}

export interface EngineCapabilities {
  kinds: Readonly<Record<DocumentKind, boolean>>;
  /** True if handles implement `render()` (bitmap). All engines implement `renderScene()`. */
  bitmap: boolean;
  password: boolean;
  legacy: boolean;
}

export interface WordHandle {
  readonly kind: "word";
  readonly pageCount: number;
  pageSize(page: number): Size;
  renderScene(page: number): Maybe<Scene>;
  render?(page: number, scale: number): Promise<Bitmap>;
  links(page: number): Maybe<LinkRef[]>;
  textRuns(page: number): Maybe<TextRun[]>;
  outline(): Maybe<OutlineItem[]>;
  find(query: string): Maybe<FindHit[]>;
  /** All text, paragraphs separated by newlines. */
  plainText(): Maybe<string>;
  info(): DocumentInfo;
  dispose(): void;
}

export interface SlideInfo { title?: string; hidden: boolean; notes?: string; section?: string; transition?: string }

export interface SlidesHandle {
  readonly kind: "slides";
  readonly slideCount: number;
  readonly slideSize: Size;
  slideInfo(slide: number): SlideInfo;
  /** Number of click steps (animation builds) on a slide; 0 means the slide is a single step. */
  clickCount(slide: number): number;
  renderScene(slide: number): Maybe<Scene>;
  render?(slide: number, scale: number): Promise<Bitmap>;
  links(slide: number): Maybe<LinkRef[]>;
  textRuns(slide: number): Maybe<TextRun[]>;
  hitTest(slide: number, x: number, y: number): Maybe<{ shapeId: number; link?: LinkRef } | null>;
  outline(): Maybe<OutlineItem[]>;
  find(query: string): Maybe<FindHit[]>;
  plainText(): Maybe<string>;
  info(): DocumentInfo;
  dispose(): void;
}

export type CellKind = "text" | "number" | "bool" | "error" | "date";

export interface FontRecord { name: string; size: number; bold: boolean; italic: boolean; underline: string; strike: boolean; color: string }
export interface BorderEdge { style: string; color: string }
export interface StyleRecord {
  font: FontRecord;
  fill?: string;
  borders: { left?: BorderEdge; right?: BorderEdge; top?: BorderEdge; bottom?: BorderEdge };
  align: { h: string; v: string; wrap: boolean; shrink: boolean; indent: number; rotation: number };
  numFmt: string;
}

export interface CellView {
  r: number; c: number;
  text: string;
  numeric: boolean;
  color?: string;
  style: number;
  cf?: {
    styleOverride?: { fill?: string; color?: string; bold?: boolean; italic?: boolean };
    scaleFill?: string;
    bar?: { frac: number; color: string; gradient: boolean };
    hideValue?: boolean;
  };
  error?: string;
}

export interface CellRange { r0: number; c0: number; r1: number; c1: number }

export interface SheetGeometry {
  /** Pixels at 96 dpi for columns/rows 0..used-1; beyond that use the defaults. */
  colWidths: Float32Array;
  rowHeights: Float32Array;
  defaultColW: number;
  defaultRowH: number;
  hiddenCols: number[];
  hiddenRows: number[];
  freeze?: { rows: number; cols: number };
  merges: CellRange[];
  showGridlines: boolean;
  showHeadings: boolean;
  rtl: boolean;
  zoom: number;
}

export interface SheetLink { r: number; c: number; target: string; internal: boolean; tooltip?: string }
export interface SheetComment { r: number; c: number; author?: string; text: string }
export interface CellDetail { formula?: string; raw: string; text: string; note?: string }
export interface SheetImage { rect: Rect; mime: string; bytes: Uint8Array }
/** A chart drawn as vector primitives at its own size (px); `rect` is its place on the sheet in px. */
export interface SheetChart { rect: Rect; scene: Scene; title?: string }
export interface SheetSpark { r: number; c: number; kind: "line" | "column" | "winloss"; values: number[]; color: string }
export interface SheetHit { r: number; c: number; text: string }

export interface SheetData {
  readonly name: string;
  readonly used: { rows: number; cols: number };
  geometry(): SheetGeometry;
  window(r0: number, r1: number, c0: number, c1: number): CellView[];
  hyperlinks(): SheetLink[];
  comments(): SheetComment[];
  cellInfo(row: number, col: number): CellDetail;
  find(query: string, opts?: { matchCase?: boolean }): SheetHit[];
  /** Pictures anchored to the sheet (px at 96 dpi from the sheet origin). */
  images(): SheetImage[];
  charts(): SheetChart[];
  sparklines(): SheetSpark[];
}

export interface SheetMeta { name: string; visible: "visible" | "hidden" | "veryHidden"; tabColor?: string }

export interface SheetHandle {
  readonly kind: "sheet";
  readonly sheets: SheetMeta[];
  styles(): StyleRecord[];
  sheet(index: number): SheetData;
  outline(): OutlineItem[];
  plainText(): string;
  info(): DocumentInfo & { dateSystem: 1900 | 1904 };
  dispose(): void;
}

export type DocumentHandle = WordHandle | SlidesHandle | SheetHandle;

export interface DocumentEngine {
  readonly capabilities: EngineCapabilities;
  open(req: OpenRequest): Promise<DocumentHandle>;
}

export type { Rect };
