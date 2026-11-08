// Bookmarks (ISO 32000-2 §12.3.3): the /Outlines tree as core OutlineItems that point at pages. Bounded in depth
// and item count, with a seen-set against /Next and /First cycles. Remote and non-GoTo actions are ignored.
// Engine: $PDFCRAFT render inspect/{model,navigation}.rs (OutlineItem: title, page, children, open).

import { buildOutlineTree, type OutlineItem } from "@viewdocs/core";
import type { PdfDocument } from "./document.js";
import { PdfString, textOf, type PdfDict } from "./objects.js";
import type { Destinations } from "./page.js";

/** Bookmarks one document may list. */
const MAX_ITEMS = 20_000;
/** Nesting depth followed. */
const MAX_DEPTH = 32;

/** Reads the bookmark tree of the document. */
export function readOutline(doc: PdfDocument, dests: Destinations): readonly OutlineItem[] {
  // No /Outlines in the catalog means no bookmarks
  const root = doc.dict(doc.dict(doc.trailer.get("Root"))?.get("Outlines"));
  if (!root) return [];
  const flat: { title: string; level: number; target: { kind: "page"; index: number } }[] = [];
  const seen = new Set<PdfDict>();
  // Depth-first walk over /First (children) and /Next (siblings): iterative over siblings, recursive over children
  // Siblings are followed iteratively through /Next; each item's children through /First one level deeper
  const walk = (first: PdfDict | undefined, level: number): void => {
    let node = first;
    for (let guard = 0; node && guard < MAX_ITEMS && flat.length < MAX_ITEMS; guard++) {
      // An item reached twice (a /Next cycle) ends the walk instead of repeating it
      if (seen.has(node)) return;
      seen.add(node);
      // Titles are text strings; whitespace is collapsed and an empty title shows as a dash
      const t = doc.resolve(node.get("Title"));
      const title = t instanceof PdfString ? textOf(t).replace(/\s+/g, " ").trim() : "";
      const index = destOf(doc, node, dests) ?? 0;
      flat.push({ title: title.length > 0 ? title : "–", level, target: { kind: "page", index } });
      if (level < MAX_DEPTH) walk(doc.dict(node.get("First")), level + 1);
      node = doc.dict(node.get("Next"));
    }
  };
  walk(doc.dict(root.get("First")), 1);
  return buildOutlineTree(flat);
}

/** The page of a bookmark: /Dest, or the destination of a GoTo action. */
function destOf(doc: PdfDocument, node: PdfDict, dests: Destinations): number | undefined {
  // A bookmark's destination is /Dest, or the destination of a GoTo action
  const d = node.get("Dest");
  if (d !== undefined) return dests.resolve(d);
  const a = doc.dict(node.get("A"));
  if (a && doc.name(a, "S") === "GoTo") return dests.resolve(a.get("D"));
  return undefined;
}
