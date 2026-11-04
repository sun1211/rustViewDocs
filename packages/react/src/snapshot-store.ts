// The renderer's copy of the host state: one vanilla store fed by `ViewerApi.onChange` (architect §4.6: stores hold metadata).
import type { Unsubscribe } from "@viewdocs/core/interfaces";
import type { ViewerApi, ViewerSnapshot } from "@viewdocs/core/services";
import { createStore, type StoreApi } from "zustand/vanilla";

/** State of the snapshot store: `undefined` until the first snapshot arrived. */
export interface SnapshotState {
  readonly snapshot: ViewerSnapshot | undefined;
}

/** A store plus the way to disconnect it from the viewer. */
export interface SnapshotStore {
  readonly store: StoreApi<SnapshotState>;
  readonly disconnect: Unsubscribe;
}

/** Subscribes first, then asks for the current state, so no change between the two is missed. */
export function createSnapshotStore(viewer: ViewerApi): SnapshotStore {
  // Pushed changes and the initial answer share the same acceptance rule
  const store = createStore<SnapshotState>(() => ({ snapshot: undefined }));
  // Never go back in time: a pushed snapshot may overtake the answer to the initial request
  const accept = (next: ViewerSnapshot): void => {
    const current = store.getState().snapshot;
    if (current && current.revision > next.revision) return;
    store.setState({ snapshot: next });
  };
  const stop = viewer.onChange(accept);
  void viewer.snapshot().then(accept);
  return { store, disconnect: stop };
}
