// Gives memory back while the app is hidden (performance round 3, N-7). When the window has been hidden for a while, the UI trims its
// bitmap cache down to the pages on screen (they are pinned) and asks the host to drop what it can rebuild. Coming back costs nothing:
// the pages on screen are still there, and only pages scrolled to afterwards are drawn again.
import { useEffect } from "react";
import { useRuntime } from "./runtime.js";

/** How long the window stays hidden before memory is given back (decision D-6: 30 seconds). */
export const MEMORY_RELEASE_DELAY_MS = 30_000;

/**
 * While `hidden` is true for `delayMs`, trims the UI's bitmap cache to the pinned pages and asks the host to release memory.
 * `hidden` comes from the platform (a browser's visibility, a window's hide): this package has no DOM, so it does not look.
 */
export function useMemoryRelease(hidden: boolean, delayMs: number = MEMORY_RELEASE_DELAY_MS): void {
  const { viewer, bitmaps } = useRuntime();
  useEffect(() => {
    // Visible: nothing to do (and a pending release from a short hide is cancelled by the cleanup below)
    if (!hidden) return undefined;
    // Hidden: wait, so a quick switch to another window costs nothing
    const timer = setTimeout(() => {
      // 1. The UI keeps its pinned entries (what is on screen) and drops every other bitmap
      bitmaps.trimTo(0);
      // 2. The host drops its bitmap cache and the engine's decoded pictures; a failed call changes nothing the user can see
      viewer.releaseMemory("background").catch(() => undefined);
    }, delayMs);
    return () => { clearTimeout(timer); };
  }, [hidden, delayMs, viewer, bitmaps]);
}
