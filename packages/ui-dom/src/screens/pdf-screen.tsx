// PdfScreen: a PDF document in the paged viewer (ADR 0021). Same layout as the Word screen: top bar, sidebar with
// thumbnails and bookmarks, continuous pages, search, go-to and status bar. Only the kind passed to the viewer differs.
import type { ReactElement } from "react";
import type { ViewerDocument } from "@viewdocs/core/services";
import { PagedTextScreen } from "./word-screen.js";

/** Props of the PDF screen. */
export interface PdfScreenProps {
  readonly doc: ViewerDocument;
}

/** A PDF document. */
export function PdfScreen({ doc }: PdfScreenProps): ReactElement {
  return <PagedTextScreen doc={doc} kind="pdf" />;
}
