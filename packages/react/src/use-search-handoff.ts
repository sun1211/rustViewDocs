// Takes a palette result addressed to this document: shows its place, then opens the find bar on a word of the passage
// with stepping anchored there, so the highlight and Enter/Shift+Enter continue from where the user chose.
import { useEffect } from "react";
import type { ChunkLocation } from "@viewdocs/core/domain";
import type { DocumentUi } from "./document-ui-store.js";
import type { SearchState } from "./use-search.js";

/** Applies `request` once when the screen is ready: `show` moves to the place, then the find bar opens on the matched word. */
export function useSearchHandoff(
  request: DocumentUi["pendingFind"],
  patch: (patch: Partial<DocumentUi>) => void,
  search: Pick<SearchState, "start">,
  ready: boolean,
  openSearch: () => void,
  show: (location: ChunkLocation) => void,
): void {
  useEffect(() => {
    // Wait until the document can be navigated (page sizes known); the request stays until then
    if (!request || !ready) return;
    // 1. Take the request: it applies once
    patch({ pendingFind: undefined });
    // 2. Show the place first, so a passage whose word the engine cannot find still lands on the right page, slide or cell
    show(request.location);
    // 3. Open the find bar on a word that really occurs there, stepping from this place instead of the top of the document
    if (request.query === "") return;
    openSearch();
    search.start(request.query, request.location);
  }, [request, ready]);
}
