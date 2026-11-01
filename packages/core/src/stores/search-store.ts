// Search store: hit count and position per document (the query text is kept only in memory for the UI).

import { createStore, type StoreApi } from "zustand/vanilla";

/** Search summary for one document. */
export interface SearchSummary { readonly query: string; readonly count: number; readonly position: number }
/** Store state. */
export interface SearchStoreState { readonly byDoc: Readonly<Record<string, SearchSummary>> }

/** Creates the search store. */
export function createSearchStore(): StoreApi<SearchStoreState> {
  return createStore<SearchStoreState>(() => ({ byDoc: {} }));
}
