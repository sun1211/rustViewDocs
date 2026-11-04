// The provider: owns the viewer connection, the snapshot store, the bitmap cache and the request queue for one UI.
import { createContext, useContext, useEffect, useMemo, type ReactElement, type ReactNode } from "react";
import type { Bitmap, OutlineItem } from "@viewdocs/core/domain";
import type { SizePt } from "@viewdocs/core/domain";
import { LruCache } from "@viewdocs/core/features";
import type { PageContent, ViewerApi } from "@viewdocs/core/services";
import { createDocumentUiStore, type DocumentUiStore } from "./document-ui-store.js";
import { LoadQueue } from "./load-queue.js";
import { createSnapshotStore, type SnapshotStore } from "./snapshot-store.js";

/** Pixel budget of the UI-side bitmap cache (the host keeps its own, larger one). */
const BITMAP_CACHE_BYTES = 192 * 1024 * 1024;
/** Byte budget of each cache of small structured results. */
const SMALL_CACHE_BYTES = 24 * 1024 * 1024;
/** Requests to the host that may run at once. */
const MAX_CONCURRENT_LOADS = 3;

/** Everything the hooks share. */
export interface ViewerRuntime {
  readonly viewer: ViewerApi;
  readonly snapshots: SnapshotStore;
  readonly bitmaps: LruCache<Bitmap>;
  /** Page and slide sizes by document revision. */
  readonly sizes: LruCache<readonly SizePt[]>;
  /** Text runs and links by page. */
  readonly content: LruCache<PageContent>;
  /** Outline trees by document revision. */
  readonly outlines: LruCache<readonly OutlineItem[]>;
  readonly queue: LoadQueue;
  readonly ui: DocumentUiStore;
}

/** Creates a runtime (exported for tests that render without a provider). */
export function createRuntime(viewer: ViewerApi): ViewerRuntime {
  // The caches are sized for pixels (bitmaps) and for structured results (everything else)
  return {
    viewer,
    snapshots: createSnapshotStore(viewer),
    bitmaps: new LruCache<Bitmap>(BITMAP_CACHE_BYTES, (b) => b.rgba.byteLength),
    // Structured results are small next to pixels; sizes are estimates that keep the caches bounded
    sizes: new LruCache<readonly SizePt[]>(SMALL_CACHE_BYTES, (s) => 64 + s.length * 24),
    content: new LruCache<PageContent>(SMALL_CACHE_BYTES, (c) => 256 + c.runs.length * 160 + c.links.length * 96),
    outlines: new LruCache<readonly OutlineItem[]>(SMALL_CACHE_BYTES, (o) => 256 + o.length * 200),
    queue: new LoadQueue(MAX_CONCURRENT_LOADS),
    ui: createDocumentUiStore(),
  };
}

const RuntimeContext = createContext<ViewerRuntime | undefined>(undefined);

/** Props of the provider. */
export interface ViewerProviderProps {
  readonly viewer: ViewerApi;
  readonly children?: ReactNode;
}

/** Makes a viewer available to the hooks below it. */
export function ViewerProvider({ viewer, children }: ViewerProviderProps): ReactElement {
  // One runtime per viewer; a new viewer (reconnect) gets a fresh cache and store
  const runtime = useMemo(() => createRuntime(viewer), [viewer]);
  // Disconnect the snapshot subscription when the provider goes away or the viewer changes
  useEffect(() => () => runtime.snapshots.disconnect(), [runtime]);
  return <RuntimeContext.Provider value={runtime}>{children}</RuntimeContext.Provider>;
}

/** The runtime; throws a clear error when used outside a provider (a programming error). */
export function useRuntime(): ViewerRuntime {
  const runtime = useContext(RuntimeContext);
  if (!runtime) throw new Error("ViewerProvider is missing above this component");
  return runtime;
}

/** The viewer API. */
export function useViewer(): ViewerApi {
  return useRuntime().viewer;
}
