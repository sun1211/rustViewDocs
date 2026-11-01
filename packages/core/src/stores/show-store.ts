// Show store: the running slide show step per document.

import { createStore, type StoreApi } from "zustand/vanilla";
import type { ShowStep } from "../domain/slides.js";

/** Store state. */
export interface ShowStoreState { readonly byDoc: Readonly<Record<string, { readonly step: ShowStep; readonly startedAt: number }>> }

/** Creates the show store. */
export function createShowStore(): StoreApi<ShowStoreState> {
  return createStore<ShowStoreState>(() => ({ byDoc: {} }));
}
