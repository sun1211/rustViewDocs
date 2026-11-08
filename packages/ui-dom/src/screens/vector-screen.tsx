// VectorScreen: a VectorCraft document in the paged viewer (ADR 0022). Same layout as the PDF screen: top bar, sidebar with thumbnails
// and the artboard outline, pages (one per artboard), search, go-to and status bar. Only the kind passed to the viewer differs.
import type { ReactElement } from "react";
import type { ViewerDocument } from "@viewdocs/core/services";
import { PagedTextScreen } from "./word-screen.js";

/** Props of the vector screen. */
export interface VectorScreenProps {
  readonly doc: ViewerDocument;
}

/** A VectorCraft document: one page per artboard. */
export function VectorScreen({ doc }: VectorScreenProps): ReactElement {
  return <PagedTextScreen doc={doc} kind="vector" />;
}
