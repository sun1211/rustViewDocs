// Hook over a sheet controller: creates it for a (document, sheet, revision), loads it and re-renders on new data.
import { useEffect, useMemo, useSyncExternalStore } from "react";
import { SheetController } from "./sheet-controller.js";
import { useRuntime } from "./runtime.js";

/** The controller for a sheet and the version that changes whenever its data does. */
export function useSheet(docId: string | undefined, sheet: number, revision: number): { readonly controller: SheetController | undefined; readonly version: number } {
  const { viewer, queue } = useRuntime();
  // A new controller per (document, sheet, revision): recalculation bumps the revision and drops the old tiles
  const controller = useMemo(() => (docId === undefined ? undefined : new SheetController(viewer, queue, docId, sheet)), [viewer, queue, docId, sheet, revision]);
  // Load on creation, dispose (and so cancel requests in flight) on replacement or unmount
  useEffect(() => {
    if (!controller) return undefined;
    void controller.init();
    return () => { controller.dispose(); };
  }, [controller]);
  const version = useSyncExternalStore(
    (listener) => (controller ? controller.subscribe(listener) : () => undefined),
    () => (controller ? controller.getVersion() : 0),
  );
  return { controller, version };
}
