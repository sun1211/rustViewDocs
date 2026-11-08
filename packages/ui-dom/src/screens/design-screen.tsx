// DesignScreen: a FigCraft document in the paged viewer (ADR 0023). Same layout as the PDF and vector screens: top bar, sidebar with thumbnails and
// the outline (document pages and their screens), pages (one per screen), search, go-to and status bar. Only the kind passed to the viewer differs.
import type { ReactElement } from "react";
import type { ViewerDocument } from "@viewdocs/core/services";
import { PagedTextScreen } from "./word-screen.js";

/** Props of the design screen. */
export interface DesignScreenProps {
  readonly doc: ViewerDocument;
}

/** A FigCraft document: one page per screen. */
export function DesignScreen({ doc }: DesignScreenProps): ReactElement {
  return <PagedTextScreen doc={doc} kind="design" />;
}
