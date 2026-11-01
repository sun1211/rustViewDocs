// Domain models shared by every layer. Pure types and constants, no I/O.

export type DocumentKind = "word" | "sheet" | "slides";

export interface Rect { x: number; y: number; w: number; h: number }
export interface Size { w: number; h: number }

/** A link found on a page/slide/sheet, in the coordinate space of that surface. */
export interface LinkRef {
  rect: Rect;
  kind: "url" | "internal" | "slide" | "action";
  target: string;
}

export interface TextRun { rect: Rect; text: string }

export interface OutlineItem {
  title: string;
  /** Page, slide or sheet index the item points at. */
  index: number;
  level: number;
  children: OutlineItem[];
}

export interface FindHit { index: number; rect: Rect; text: string }

export interface DocumentInfo {
  kind: DocumentKind;
  title?: string;
  author?: string;
  warnings: string[];
  /** Fonts the document names that the host cannot supply (best effort). */
  missingFonts: string[];
}

export interface OpenLimits {
  maxFileBytes: number;
  maxEntries: number;
  maxPartBytes: number;
  maxTotalBytes: number;
  /** Largest allowed uncompressed/compressed ratio of a single part. */
  maxRatio: number;
  maxXmlDepth: number;
  maxXmlNodes: number;
  maxPages: number;
}

export const DEFAULT_LIMITS: OpenLimits = {
  maxFileBytes: 256 * 1024 * 1024,
  maxEntries: 20_000,
  maxPartBytes: 128 * 1024 * 1024,
  maxTotalBytes: 512 * 1024 * 1024,
  maxRatio: 1000,
  maxXmlDepth: 256,
  maxXmlNodes: 5_000_000,
  maxPages: 5000,
};

/** Excel grid limits (rows x columns), also the bound for any sheet address. */
export const MAX_ROWS = 1_048_576;
export const MAX_COLS = 16_384;

export interface ViewSettings {
  zoom: number;
  layout: "continuous" | "single" | "facing";
  theme: "light" | "dark" | "sepia";
  showGridlines: boolean;
  showFormulas: boolean;
}

export const DEFAULT_VIEW_SETTINGS: ViewSettings = {
  zoom: 1, layout: "continuous", theme: "light", showGridlines: true, showFormulas: false,
};

export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 8;
export function clampZoom(z: number): number {
  if (!Number.isFinite(z)) return 1;
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, z));
}
