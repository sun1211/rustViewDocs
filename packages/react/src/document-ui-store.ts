// Per-document view state that lives in the UI: zoom, fit mode, layout, current page or slide, sheet tab, panels.
// Transitions use core's pure zoom functions (architect §4.3 `features/paged-view`); nothing here touches the engine.
import { MAX_ZOOM, MIN_ZOOM, clampZoom, nextZoomStep, previousZoomStep } from "@viewdocs/core/features";
import type { ChunkLocation, DocumentKind, PageLayoutMode } from "@viewdocs/core/domain";
import { createStore, type StoreApi } from "zustand/vanilla";

/** How the zoom is chosen: a fixed value, or recomputed from the viewport (defined in core so the pure fit maths shares it). */
export type { FitMode } from "@viewdocs/core/features";
import type { FitMode } from "@viewdocs/core/features";

/** The sidebar tab shown for Word documents. */
export type SidebarTab = "thumbs" | "outline";

/** A search result the user chose in the palette: the place to show and a word that really occurs there (for the find bar). */
export interface PendingFind {
  readonly query: string;
  readonly location: ChunkLocation;
}

/** UI state of one document. */
export interface DocumentUi {
  readonly zoom: number;
  readonly fit: FitMode;
  readonly layout: PageLayoutMode;
  /** Current page or slide (0-based). */
  readonly current: number;
  /** Active sheet tab. */
  readonly sheet: number;
  readonly sidebarTab: SidebarTab;
  /** Sidebar visibility for sheets (Word and Slides use the saved preference). */
  readonly sheetSidebarOpen: boolean;
  readonly notesOpen: boolean;
  readonly gridOpen: boolean;
  /** Selected cell of the active sheet. */
  readonly cell: { readonly row: number; readonly col: number } | undefined;
  /** A palette result waiting for the document's screen to open at it (the screen takes it once and clears it). */
  readonly pendingFind: PendingFind | undefined;
}

/** State of the store: UI state by document id. */
export interface DocumentUiState {
  readonly byDoc: Readonly<Record<string, DocumentUi>>;
}

/** Defaults for a document that has no state yet; Word and PDF fit the width, Slides and vector artboards the page, until the user zooms. */
export function initialDocumentUi(kind: DocumentKind): DocumentUi {
  const fit: FitMode = kind === "word" || kind === "pdf" ? "width" : kind === "slides" || kind === "vector" || kind === "design" ? "page" : "none";
  return { zoom: 1, fit, layout: "continuous", current: 0, sheet: 0, sidebarTab: "thumbs", sheetSidebarOpen: false, notesOpen: false, gridOpen: false, cell: undefined, pendingFind: undefined };
}

/** The store and its actions. */
export interface DocumentUiStore {
  readonly store: StoreApi<DocumentUiState>;
  /** Merges a patch into a document's state (creating it from the defaults for `kind` first). */
  patch(docId: string, kind: DocumentKind, patch: Partial<DocumentUi>): void;
  /** Forgets a closed document. */
  drop(docId: string): void;
}

/** Creates the store. */
export function createDocumentUiStore(): DocumentUiStore {
  // Both actions replace the state immutably so subscribers see a new object
  const store = createStore<DocumentUiState>(() => ({ byDoc: {} }));
  return {
    store,
    patch(docId, kind, patch) {
      store.setState((s) => {
        // Start from the defaults on first use, then apply the patch
        const base = s.byDoc[docId] ?? initialDocumentUi(kind);
        return { byDoc: { ...s.byDoc, [docId]: { ...base, ...patch } } };
      });
    },
    drop(docId) {
      store.setState((s) => {
        // Rebuild without the closed document (the state is immutable)
        const rest = { ...s.byDoc };
        delete rest[docId];
        return { byDoc: rest };
      });
    },
  };
}

/** Zoom after "zoom in": the next step, leaving fit mode. */
export function zoomedIn(zoom: number): Partial<DocumentUi> {
  return { zoom: clampZoom(nextZoomStep(zoom)), fit: "none" };
}

/** Zoom after "zoom out": the previous step, leaving fit mode. */
export function zoomedOut(zoom: number): Partial<DocumentUi> {
  return { zoom: clampZoom(previousZoomStep(zoom)), fit: "none" };
}

/** The allowed zoom range, for sliders and input validation. */
export const ZOOM_RANGE = { min: MIN_ZOOM, max: MAX_ZOOM } as const;
