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

/** Deep equality of snapshot data: plain objects, arrays and primitives (a snapshot is metadata, never class instances or bytes). */
function sameData(a: unknown, b: unknown): boolean {
  // 1. Identical values (including the same object) and values of different kinds
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || typeof b !== "object" || !a || !b) return false;
  // 2. Arrays element by element, in order
  if (Array.isArray(a) || Array.isArray(b)) return Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((v, i) => sameData(v, b[i]));
  // 3. Objects key by key (an absent key and a key holding undefined are the same here: the wire drops undefined members)
  const x = a as Record<string, unknown>, y = b as Record<string, unknown>;
  const keys = new Set([...Object.keys(x), ...Object.keys(y)]);
  for (const k of keys) if (!sameData(x[k], y[k])) return false;
  return true;
}

/** The previous value when it equals the new one, else the new one: unchanged parts keep their identity from snapshot to snapshot. */
function keep<T>(previous: T | undefined, next: T): T {
  return previous !== undefined && sameData(previous, next) ? previous : next;
}

/**
 * The new snapshot with every unchanged part replaced by the previous snapshot's object: each document, the document list, the view
 * settings, recents, capabilities and the index state. Components that depend on one of them re-render only when it changed (an
 * index-progress snapshot used to give every document a new object, and with them every memoised child). A failed open is NOT shared:
 * it is an event, not state, and each snapshot that carries it is a new occurrence for the UI (a retry that fails the same way is
 * announced again and folds into the card of the first failure).
 */
export function shareStructure(previous: ViewerSnapshot | undefined, next: ViewerSnapshot): ViewerSnapshot {
  // Nothing to share with before the first snapshot
  if (!previous) return next;
  // Documents one by one (by id), then the list itself when every element and the order are the same
  const byId = new Map(previous.documents.map((d) => [d.id, d] as const));
  const documents = next.documents.map((d) => keep(byId.get(d.id), d));
  const sameList = documents.length === previous.documents.length && documents.every((d, i) => d === previous.documents[i]);
  return {
    ...next,
    documents: sameList ? previous.documents : documents,
    view: keep(previous.view, next.view), recents: keep(previous.recents, next.recents), capabilities: keep(previous.capabilities, next.capabilities),
    searchIndex: keep(previous.searchIndex, next.searchIndex), dialog: keep(previous.dialog, next.dialog), show: keep(previous.show, next.show),
  };
}

/** Subscribes first, then asks for the current state, so no change between the two is missed. */
export function createSnapshotStore(viewer: ViewerApi): SnapshotStore {
  // Pushed changes and the initial answer share the same acceptance rule
  const store = createStore<SnapshotState>(() => ({ snapshot: undefined }));
  // Never go back in time: a pushed snapshot may overtake the answer to the initial request
  const accept = (next: ViewerSnapshot): void => {
    const current = store.getState().snapshot;
    if (current && current.revision > next.revision) return;
    // The snapshot is new (its revision moved) but whatever did not change keeps its object
    store.setState({ snapshot: shareStructure(current, next) });
  };
  const stop = viewer.onChange(accept);
  void viewer.snapshot().then(accept);
  return { store, disconnect: stop };
}
