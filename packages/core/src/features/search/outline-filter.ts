// Filtering an outline by a query: the entries that match, with their ancestors kept for context, in document order.
// Reference: gitextension/docs/researchs/hybrid_search.md §4.1 (quick filter), here ranked by the same engine as everything else.

import type { OutlineItem } from "../../domain/models.js";
import { rankEntries, type RankableEntry } from "./rank-entries.js";

/** Most outline entries considered (an outline is a tree of headings; this bounds a hostile one). */
export const MAX_OUTLINE_ENTRIES = 5000;

/** The outline reduced to entries that match `query`. A blank query returns the outline unchanged. */
export function filterOutline(items: readonly OutlineItem[], query: string): readonly OutlineItem[] {
  if (query.trim() === "") return items;
  // 1. Flatten with a path id ("0.2.1" = third child of the first item's second child), so a match can be found again
  const entries: Array<RankableEntry<string>> = [];
  const collect = (list: readonly OutlineItem[], prefix: string): void => {
    // Walks the tree depth-first, so entries come out in document order
    list.forEach((item, i) => {
      // A hostile outline stops here instead of growing without bound
      if (entries.length >= MAX_OUTLINE_ENTRIES) return;
      const id = prefix === "" ? String(i) : `${prefix}.${i}`;
      entries.push({ id, title: item.title, value: id });
      collect(item.children, id);
    });
  };
  collect(items, "");
  // 2. The engine decides which entries match (typos and prefixes included); order is dropped, the outline keeps its own
  const matched = new Set(rankEntries(query, entries).map((r) => r.id));
  // 3. Keep an entry when it matches or one of its descendants does; children are pruned the same way
  const prune = (list: readonly OutlineItem[], prefix: string): OutlineItem[] => {
    // Children are pruned first, so an entry knows whether anything below it matched
    const kept: OutlineItem[] = [];
    list.forEach((item, i) => {
      const id = prefix === "" ? String(i) : `${prefix}.${i}`;
      const children = prune(item.children, id);
      // An ancestor of a match stays so the user sees where the match sits
      if (matched.has(id) || children.length > 0) kept.push({ ...item, children });
    });
    return kept;
  };
  return prune(items, "");
}
