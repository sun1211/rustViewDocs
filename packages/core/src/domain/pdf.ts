// PDF-kind view type (ADR 0021). A PDF page has one fixed layout, so the only view choice that changes pixels is the paper.

import type { PaperTheme } from "./models.js";

/** What the viewer may change about how a PDF is drawn (the pages themselves never re-flow). */
export interface PdfView {
  /** Paper colour scheme: light leaves document colours alone; dark and sepia remap them as for Word pages. */
  readonly paper: PaperTheme;
}
