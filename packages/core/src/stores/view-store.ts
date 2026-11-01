// View store: per-document view state for the UI (zoom, current page, sheet, Word view).

import { createStore, type StoreApi } from "zustand/vanilla";
import type { DocumentViewState } from "../services/view-service.js";

/** Store state. */
export interface ViewStoreState { readonly byDoc: Readonly<Record<string, DocumentViewState>> }

/** Creates the view store. */
export function createViewStore(): StoreApi<ViewStoreState> {
  return createStore<ViewStoreState>(() => ({ byDoc: {} }));
}

/** Selects one document's view state. */
export function selectView(s: ViewStoreState, docId: string): DocumentViewState | undefined {
  return s.byDoc[docId];
}
