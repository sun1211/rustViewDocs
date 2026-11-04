// Keyboard commands for the paged screens as a pure function of screen state, so each binding is testable.
import type { Command } from "./keys.js";

/** What a paged screen offers to commands. */
export interface PagedCommandInput {
  readonly paged: {
    readonly count: number;
    readonly goTo: (index: number) => void;
    readonly zoomIn: () => void;
    readonly zoomOut: () => void;
    readonly setZoom: (zoom: number) => void;
    readonly setFit: (fit: "width" | "page") => void;
  };
  readonly current: number;
  readonly searchOpen: boolean;
  readonly gotoOpen: boolean;
  readonly openSearch: () => void;
  readonly closeSearch: () => void;
  readonly openGoto: () => void;
  readonly closeGoto: () => void;
  readonly toggleSidebar: () => void;
  readonly search: { readonly next: () => void; readonly previous: () => void };
  readonly fullscreen: () => void;
  readonly canFullscreen: boolean;
}

/** Builds the command handler of a paged screen. */
export function commandsForPaged(i: PagedCommandInput): (command: Command) => void {
  return (command) => {
    // Search and navigation first, then zoom
    // Escape closes the innermost open thing
    switch (command) {
      case "search": i.openSearch(); return;
      case "search-next": i.search.next(); return;
      case "search-previous": i.search.previous(); return;
      case "goto": i.openGoto(); return;
      case "next-page": i.paged.goTo(i.current + 1); return;
      case "previous-page": i.paged.goTo(i.current - 1); return;
      case "first-page": i.paged.goTo(0); return;
      case "last-page": i.paged.goTo(i.paged.count - 1); return;
      case "zoom-in": i.paged.zoomIn(); return;
      case "zoom-out": i.paged.zoomOut(); return;
      case "zoom-actual": i.paged.setZoom(1); return;
      case "fit-width": i.paged.setFit("width"); return;
      case "fit-page": i.paged.setFit("page"); return;
      case "toggle-sidebar": i.toggleSidebar(); return;
      case "fullscreen": if (i.canFullscreen) i.fullscreen(); return;
      case "escape":
        // Escape closes the innermost thing first: go-to, then search
        if (i.gotoOpen) i.closeGoto(); else if (i.searchOpen) i.closeSearch();
        return;
      default: return;
    }
  };
}
