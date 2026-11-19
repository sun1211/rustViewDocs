// Models shared by all document kinds (architect §4.3 domain/models). Pure data, no behaviour.

import type { RectPt } from "./units.js";

/** The six document kinds, as data (no TS enum, convention §7). `pdf` joined with ADR 0021, `vector` with ADR 0022, `design` with ADR 0023. */
export const DOCUMENT_KINDS = ["word", "sheet", "slides", "pdf", "vector", "design"] as const;
/** A document kind. */
export type DocumentKind = (typeof DOCUMENT_KINDS)[number];

/** RGBA image with straight (non-premultiplied) alpha, row-major, 4 bytes per pixel. */
export interface Bitmap { readonly width: number; readonly height: number; readonly rgba: Uint8Array }

/** Paper colour scheme used when rendering pages (WordCraft `render` dark/sepia paper). */
export const PAPER_THEMES = ["light", "dark", "sepia"] as const;
/** A paper theme. */
export type PaperTheme = (typeof PAPER_THEMES)[number];

/** The app themes: the whole product has exactly these two (there is no "follow the system" choice to keep). */
export const APP_THEMES = ["light", "dark"] as const;
/** An app theme. */
export type AppTheme = (typeof APP_THEMES)[number];

/** Reasons a reader skipped or approximated something; translated by the UI via `@viewdocs/i18n`. */
export const WARNING_CODES = [
  "image-skipped", "object-not-drawn", "chart-not-drawn", "part-missing", "sheet-skipped", "pages-truncated",
  "fonts-substituted", "effect-not-drawn", "feature-not-supported", "repaired", "font-not-loaded",
] as const;
/** A warning code. */
export type WarningCode = (typeof WARNING_CODES)[number];
/** One reader warning; `count` aggregates repeats so a document reports each code once. */
export interface Warning { readonly code: WarningCode; readonly count: number }

/** Metadata about an open document. Title/author are document content and are never logged (convention §13). */
export interface DocumentInfo {
  readonly kind: DocumentKind;
  /** Source format as a lowercase extension-like id ("docx", "xls", "csv"…). */
  readonly sourceFormat: string;
  readonly encrypted: boolean;
  readonly title?: string;
  readonly author?: string;
}

/** Where a link leads; internal targets are navigated in-app, `url` goes through the link policy. */
export type LinkTarget =
  | { readonly kind: "url"; readonly url: string }
  | { readonly kind: "page"; readonly page: number }
  | { readonly kind: "slide"; readonly slide: number }
  | { readonly kind: "bookmark"; readonly name: string }
  | { readonly kind: "action"; readonly action: "next" | "previous" | "first" | "last" | "end-show" }
  | { readonly kind: "cell"; readonly sheet: string; readonly ref: string };

/** A clickable region on a page or slide. */
export interface LinkRegion { readonly rect: RectPt; readonly target: LinkTarget }

/** A run of text on a page/slide with per-character boundaries, for selection, copy and accessibility. */
export interface TextRun {
  readonly rect: RectPt;
  readonly text: string;
  /** x of each character boundary in points, length `text.length + 1`, ascending. */
  readonly edgesPt: readonly number[];
  /**
   * Turned text (rotated or vertical text boxes): `rect` and `edgesPt` are in the run's own unturned frame, and the run
   * is drawn turned `deg` degrees clockwise about (cx, cy) in page points.
   */
  readonly turn?: { readonly deg: number; readonly cx: number; readonly cy: number };
}

/** A text position: run index on a page (or slide) plus a character offset in that run. */
export interface Pos { readonly page: number; readonly run: number; readonly offset: number }

/** Result of a hit test. */
export interface Hit { readonly pos?: Pos; readonly link?: LinkRegion; readonly shapeId?: number }

/** What an outline entry points at. */
export interface OutlineTarget { readonly kind: "page" | "slide" | "sheet"; readonly index: number }
/** One entry of a document outline (headings, slide titles/sections, sheet tabs). */
export interface OutlineItem { readonly title: string; readonly level: number; readonly target: OutlineTarget; readonly children: readonly OutlineItem[] }

/** Options for find. */
export interface FindOptions { readonly matchCase?: boolean; readonly wholeWord?: boolean; readonly maxResults?: number }

/** A search hit: on a page/slide (with a rectangle) or in a sheet cell. */
export type FindHit =
  | { readonly kind: "paged"; readonly index: number; readonly rect: RectPt; readonly text: string }
  | { readonly kind: "cell"; readonly sheet: number; readonly row: number; readonly col: number; readonly text: string };

/** A font the engine may use (pack, system or user font). Bytes are TrueType/OpenType. */
export interface FontFile {
  readonly id: string;
  readonly family: string;
  readonly style: "regular" | "bold" | "italic" | "bold-italic";
  readonly bytes: Uint8Array;
}

/** Engine-side content sniff result. */
export interface EngineDetection { readonly kind: DocumentKind; readonly format: string; readonly encrypted: boolean }

/** Named hostile-input limits (convention §11.2); every one has a default per platform in `formats/limits`. */
export interface OpenLimits {
  /** Hard cap on the file size; above it the open is refused. */
  readonly maxFileBytes: number;
  /** Soft cap: above it the user confirms first (`confirmLargeFile`). */
  readonly softFileBytes: number;
  readonly maxOpenMillis: number;
  readonly maxPages: number;
  readonly maxBitmapSide: number;
  readonly maxRenderScale: number;
  readonly maxCellWindow: number;
  readonly maxSearchResults: number;
  readonly maxMediaBytes: number;
  readonly maxZipEntries: number;
  readonly maxPartBytes: number;
  readonly maxTotalBytes: number;
  readonly maxCompressionRatio: number;
  readonly maxXmlDepth: number;
  readonly maxXmlNodes: number;
  /** Bytes of decoded pictures and their reduced copies the engine keeps while drawing (one budget for all documents). */
  readonly maxDecodedImageBytes: number;
}

/** Persisted view preferences (no document content). */
export interface ViewSettings {
  readonly zoom: number;
  readonly layout: PageLayoutMode;
  readonly paper: PaperTheme;
  /**
   * The app theme the user has settled on. Absent until then: core cannot read the operating system, so the UI resolves an absent
   * value from the system once, on the first launch, and saves the result here. After that it only changes when the user picks.
   * Files written before Auto was removed hold "system"; that is not a theme, so it reads as absent and gets the same treatment.
   */
  readonly appTheme?: AppTheme;
  readonly showMarkup: boolean;
  readonly showFieldCodes: boolean;
  readonly showGridlines: boolean;
  readonly showFormulas: boolean;
  /** Sidebar (thumbnails, outline) open in Word and Slides; remembered across sessions. */
  readonly showSidebar: boolean;
  /** Status bar visible; "Show status bar" in the More menu. */
  readonly showStatusBar: boolean;
}

/** How pages are arranged in the paged viewer. */
export const PAGE_LAYOUT_MODES = ["continuous", "single", "facing"] as const;
/** A page layout mode. */
export type PageLayoutMode = (typeof PAGE_LAYOUT_MODES)[number];

/** A recent file: display name plus an opaque source id; never content (convention §11.4). */
export interface RecentFile { readonly name: string; readonly sourceId: string; readonly kind?: DocumentKind; readonly openedAt: number }
