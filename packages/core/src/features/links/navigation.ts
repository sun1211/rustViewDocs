// Turning link targets into in-app navigation (architect §7.5). Classification of URLs lives in formats/links.

import type { LinkTarget } from "../../domain/models.js";
import { parseA1 } from "../grid-view/labels.js";

/** Where the view should go for an internal link. */
export type NavigationTarget =
  | { readonly kind: "page"; readonly page: number }
  | { readonly kind: "slide"; readonly slide: number }
  | { readonly kind: "show-action"; readonly action: "next" | "previous" | "first" | "last" | "end-show" }
  | { readonly kind: "cell"; readonly sheet: string; readonly row: number; readonly col: number };

/** Resolves an internal target; bookmarks are looked up through `bookmarkPage`. External URLs return undefined. */
export function resolveNavigation(t: LinkTarget, bookmarkPage: (name: string) => number | undefined): NavigationTarget | undefined {
  switch (t.kind) {
    case "page": return { kind: "page", page: t.page };
    case "slide": return { kind: "slide", slide: t.slide };
    case "action": return { kind: "show-action", action: t.action };
    case "bookmark": {
      // An unknown bookmark is a dead link: nothing to navigate to
      const page = bookmarkPage(t.name);
      return page === undefined ? undefined : { kind: "page", page };
    }
    case "cell": {
      // "Sheet2!B3" style refs: the cell part must be a valid A1 address
      const a = parseA1(t.ref);
      return a ? { kind: "cell", sheet: t.sheet, row: a.row, col: a.col } : undefined;
    }
    case "url": return undefined;
  }
}

/** Splits an Excel location "Sheet 2!B3" / "'My Sheet'!B3" into sheet and cell parts. */
export function parseSheetLocation(location: string): { readonly sheet: string; readonly ref: string } | undefined {
  const bang = location.lastIndexOf("!");
  if (bang < 0) return undefined;
  // Quoted sheet names double their apostrophes
  const sheet = location.slice(0, bang).replace(/^'(.*)'$/, "$1").replace(/''/g, "'");
  return { sheet, ref: location.slice(bang + 1).replace(/\$/g, "") };
}
