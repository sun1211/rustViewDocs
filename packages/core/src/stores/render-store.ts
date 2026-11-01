// Render index store: which page keys are ready (keys only, never pixels; architect §4.6).

import { createStore, type StoreApi } from "zustand/vanilla";

/** Store state: ready keys per document. */
export interface RenderStoreState { readonly ready: Readonly<Record<string, readonly string[]>> }

/** Most keys remembered per document (older ones were evicted from the cache anyway). */
export const MAX_READY_KEYS = 256;

/** Creates the render index store. */
export function createRenderStore(): StoreApi<RenderStoreState> {
  return createStore<RenderStoreState>(() => ({ ready: {} }));
}
