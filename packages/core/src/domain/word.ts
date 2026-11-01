// Word-kind request and view types (WordCraft `ViewMode`, `RenderOptions`).

import type { PaperTheme } from "./models.js";
import type { RectPt } from "./units.js";

/** How a Word document is laid out and what review markup is shown. */
export interface WordView {
  /** print = paginated pages; web = one continuous page at `webWidthPt`; read = larger text, narrow pages. */
  readonly mode: "print" | "web" | "read";
  /** Show tracked changes and comments ("All Markup") or the result only ("No Markup"). */
  readonly markup: boolean;
  /** Show field codes ({ PAGE }) instead of field results. */
  readonly fieldCodes: boolean;
  readonly paper: PaperTheme;
  /** Width for web mode, in points. */
  readonly webWidthPt?: number;
}

/** Render a whole page at `scale` device pixels per point. */
export interface PageRenderRequest { readonly page: number; readonly scale: number }
/** Render a rectangle of a page (a tile for high zoom). */
export interface AreaRenderRequest { readonly page: number; readonly scale: number; readonly area: RectPt }
