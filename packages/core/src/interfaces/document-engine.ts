// The engine contract (architect §4.4; ADR 0005). Implemented by the document engine `@viewdocs/engine-ts`
// (ADR 0018) and by the test fake. Adding an operation needs an ADR and an `engineApiVersion` bump (convention §11.1).

import type { Bitmap, DocumentInfo, DocumentKind, EngineDetection, FindHit, FindOptions, FontFile, Hit, LinkRegion, OpenLimits, OutlineItem, Pos, TextRun, Warning } from "../domain/models.js";
import type { CellInfo, CellRange, CellView, SheetGeometry, SheetObjects, SheetSummary, StyleRecord } from "../domain/sheet.js";
import type { MediaItem, ShowStartOptions, ShowStep, SlideInfo, SlideRenderRequest } from "../domain/slides.js";
import type { PointPt, RectPt, SizePt } from "../domain/units.js";
import type { PdfView } from "../domain/pdf.js";
import type { AreaRenderRequest, PageRenderRequest, WordView } from "../domain/word.js";

/** Current contract version; adapters report the version they implement. 2 = the `pdf` kind (ADR 0021), 3 = the `vector` kind (ADR 0022), 4 = the `design` kind (ADR 0023). */
export const ENGINE_API_VERSION = 4;

/** What the engine can do per kind (architect §4.5). */
export interface KindCapabilities {
  /** Source formats this engine reads for the kind (extension-like ids). */
  readonly formats: readonly string[];
  /** Encrypted files can be opened with a password. */
  readonly password: boolean;
  /** Legacy binary formats among `formats`. */
  readonly legacy: readonly string[];
  /** Sheet recalculation is available (sheet kind only). */
  readonly recalc: boolean;
}
/** Engine capabilities for all kinds. */
export type EngineCapabilities = Readonly<Record<DocumentKind, KindCapabilities>>;

/** Bytes plus limits; never a path (convention §11.1). The password lives in memory only. */
export interface EngineOpenRequest {
  readonly name: string;
  readonly bytes: Uint8Array;
  readonly password?: string;
  readonly limits: OpenLimits;
}

/** The only door to the engine. */
export interface DocumentEngine {
  readonly engineApiVersion: number;
  readonly capabilities: EngineCapabilities;
  /** Authoritative content sniff; `undefined` = not a supported document. */
  detect(head: Uint8Array, name: string): Promise<EngineDetection | undefined>;
  /** Opens bytes; rejects with typed errors (NeedsPasswordError, WrongPasswordError, CorruptDocumentError…). */
  open(req: EngineOpenRequest, signal?: AbortSignal): Promise<EngineDocument>;
  /** Registers fonts the engine may use; idempotent per font id. */
  registerFonts(fonts: readonly FontFile[]): Promise<void>;
  /**
   * Drops what the engine can rebuild (decoded pictures and their reduced copies) so a hidden or idle app holds less memory.
   * Open documents are unaffected: whatever is needed again is made again, with the same result. Optional: an engine with no
   * such caches does not have it.
   */
  releaseMemory?(): void;
}

/** Common to every open document. */
export interface HandleBase {
  readonly kind: DocumentKind;
  readonly info: DocumentInfo;
  /** What the reader skipped or approximated. */
  readonly warnings: readonly Warning[];
  /** Font families the document asks for that were substituted. */
  readonly missingFonts: readonly string[];
  /** Frees engine memory; idempotent. */
  dispose(): void;
}

/** Word: paged, rendered to bitmaps. */
export interface WordHandle extends HandleBase {
  readonly kind: "word";
  /** Page count for the current view (changes after `setView`). */
  readonly pageCount: number;
  pageSize(index: number): SizePt;
  setView(view: WordView): void;
  render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap>;
  renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap>;
  hitTest(page: number, pt: PointPt): Hit | undefined;
  selectionRects(from: Pos, to: Pos): readonly { readonly page: number; readonly rect: RectPt }[];
  textRuns(page: number): readonly TextRun[];
  text(range?: { readonly from: Pos; readonly to: Pos }): string;
  find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]>;
  outline(): readonly OutlineItem[];
  links(page: number): readonly LinkRegion[];
}

/** PDF: fixed-layout pages rendered to bitmaps (ADR 0021); the Word shape without re-layout. */
export interface PdfHandle extends HandleBase {
  readonly kind: "pdf";
  readonly pageCount: number;
  /** Page size in points: the crop box after /Rotate, times /UserUnit. */
  pageSize(index: number): SizePt;
  /** Paper theme for later renders (pixels only; the pages do not change). */
  setView(view: PdfView): void;
  render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap>;
  renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap>;
  hitTest(page: number, pt: PointPt): Hit | undefined;
  selectionRects(from: Pos, to: Pos): readonly { readonly page: number; readonly rect: RectPt }[];
  textRuns(page: number): readonly TextRun[];
  text(range?: { readonly from: Pos; readonly to: Pos }): string;
  find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]>;
  outline(): readonly OutlineItem[];
  links(page: number): readonly LinkRegion[];
}

/**
 * Vector art: a VectorCraft document, one page per artboard, rendered to bitmaps (ADR 0022). The PDF shape: fixed pages that never re-flow,
 * so the only view choice is the paper theme (`PdfView` serves both).
 */
export interface VectorHandle extends HandleBase {
  readonly kind: "vector";
  /** Artboards. */
  readonly pageCount: number;
  /** Artboard size in points. */
  pageSize(index: number): SizePt;
  /** Paper theme for later renders (pixels only; the artboards do not change). */
  setView(view: PdfView): void;
  render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap>;
  renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap>;
  hitTest(page: number, pt: PointPt): Hit | undefined;
  selectionRects(from: Pos, to: Pos): readonly { readonly page: number; readonly rect: RectPt }[];
  textRuns(page: number): readonly TextRun[];
  text(range?: { readonly from: Pos; readonly to: Pos }): string;
  find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]>;
  outline(): readonly OutlineItem[];
  links(page: number): readonly LinkRegion[];
}

/**
 * Interface design: a FigCraft document, one page per screen (a top-level frame of a document page), rendered to bitmaps (ADR 0023). The PDF shape:
 * fixed pages that never re-flow, so the only view choice is the paper theme (`PdfView` serves all three).
 */
export interface DesignHandle extends HandleBase {
  readonly kind: "design";
  /** Screens. */
  readonly pageCount: number;
  /** Screen size in points (design units). */
  pageSize(index: number): SizePt;
  /** Paper theme for later renders (pixels only; the screens do not change). */
  setView(view: PdfView): void;
  render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap>;
  renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap>;
  hitTest(page: number, pt: PointPt): Hit | undefined;
  selectionRects(from: Pos, to: Pos): readonly { readonly page: number; readonly rect: RectPt }[];
  textRuns(page: number): readonly TextRun[];
  text(range?: { readonly from: Pos; readonly to: Pos }): string;
  find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]>;
  outline(): readonly OutlineItem[];
  links(page: number): readonly LinkRegion[];
}

/** The engine's slide-show state machine (DeckCraft `anim::ShowState` + `Timeline`). */
export interface SlideShowController {
  start(opts?: ShowStartOptions): ShowStep;
  readonly current: ShowStep | undefined;
  /** Advances one click or slide; undefined when the show has ended. */
  next(): ShowStep | undefined;
  previous(): ShowStep | undefined;
  goto(slide: number): ShowStep;
  /** Renders the current step at `timeMs` since the step began (transition then animations). */
  frame(timeMs: number, scale: number, signal?: AbortSignal): Promise<Bitmap>;
  customShows(): readonly string[];
}

/** Slides: paged, rendered to bitmaps, with a show. */
export interface SlidesHandle extends HandleBase {
  readonly kind: "slides";
  readonly slideCount: number;
  readonly slideSize: SizePt;
  slideInfo(index: number): SlideInfo;
  render(req: SlideRenderRequest, signal?: AbortSignal): Promise<Bitmap>;
  links(index: number): readonly LinkRegion[];
  textRuns(index: number): readonly TextRun[];
  hitTest(index: number, pt: PointPt): Hit | undefined;
  media(index: number): readonly MediaItem[];
  find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]>;
  outline(): readonly OutlineItem[];
  readonly show: SlideShowController;
}

/** Sheets: data drawn by TypeScript (ADR 0008). */
export interface SheetHandle extends HandleBase {
  readonly kind: "sheet";
  readonly sheets: readonly SheetSummary[];
  styles(): readonly StyleRecord[];
  geometry(sheet: number): SheetGeometry;
  /** Cells inside the range (capped by `maxCellWindow`). */
  window(sheet: number, range: CellRange): readonly CellView[];
  objects(sheet: number): SheetObjects;
  cellInfo(sheet: number, row: number, col: number): CellInfo;
  find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]>;
  outline(): readonly OutlineItem[];
  /** Optional; present when `capabilities.sheet.recalc` is true. Off by default. */
  recalc?(sheet?: number, signal?: AbortSignal): Promise<void>;
}

/** Any open document. */
export type EngineDocument = WordHandle | PdfHandle | VectorHandle | DesignHandle | SlidesHandle | SheetHandle;

/** Rectangle helper type re-exported for adapters. */
export type { RectPt };
