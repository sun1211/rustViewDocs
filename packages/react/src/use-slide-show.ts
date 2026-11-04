// Slide show actions over the host's show state (architect §7.4). The step itself arrives in the snapshot.
import { useCallback, useMemo } from "react";
import type { ShowStartOptions } from "@viewdocs/core/domain";
import { useRuntime } from "./runtime.js";

/** Commands for the running show. All are fire-and-forget: the next snapshot carries the new step. */
export interface SlideShowActions {
  readonly start: (docId: string, options?: ShowStartOptions) => void;
  readonly next: (docId: string) => void;
  readonly previous: (docId: string) => void;
  readonly goto: (docId: string, slide: number) => void;
  readonly stop: (docId: string) => void;
}

/** Actions to drive a slide show. */
export function useSlideShow(): SlideShowActions {
  // Each command is wrapped once so components get stable function identities
  // The show lives in the host; these actions only send commands
  const { viewer } = useRuntime();
  const start = useCallback((docId: string, options: ShowStartOptions = {}) => { void viewer.startShow(docId, options); }, [viewer]);
  const next = useCallback((docId: string) => { void viewer.showNext(docId); }, [viewer]);
  const previous = useCallback((docId: string) => { void viewer.showPrevious(docId); }, [viewer]);
  const goto = useCallback((docId: string, slide: number) => { void viewer.showGoto(docId, slide); }, [viewer]);
  const stop = useCallback((docId: string) => { void viewer.stopShow(docId); }, [viewer]);
  return useMemo(() => ({ start, next, previous, goto, stop }), [start, next, previous, goto, stop]);
}
