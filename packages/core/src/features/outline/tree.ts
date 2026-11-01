// Outline trees: headings (WordCraft `layout::outline`), slide sections, sheet tabs.

import type { OutlineItem, OutlineTarget } from "../../domain/models.js";

/** A heading before nesting. */
export interface FlatHeading { readonly title: string; readonly level: number; readonly target: OutlineTarget }

/** Builds a tree; a jump of several levels nests under the nearest shallower item. */
export function buildOutlineTree(flat: readonly FlatHeading[]): readonly OutlineItem[] {
  interface Node { title: string; level: number; target: OutlineTarget; children: Node[] }
  const root: Node[] = [];
  // Stack of open parents from shallowest to deepest
  const stack: Node[] = [];
  for (const h of flat) {
    const item: Node = { title: h.title, level: h.level, target: h.target, children: [] };
    // Close every open item at the same or a deeper level: the new heading is their sibling
    while (stack.length && stack[stack.length - 1]!.level >= h.level) stack.pop();
    (stack.length ? stack[stack.length - 1]!.children : root).push(item);
    stack.push(item);
  }
  return root;
}

/** Depth-first list of every item. */
export function flattenOutline(items: readonly OutlineItem[]): readonly OutlineItem[] {
  return items.flatMap((i) => [i, ...flattenOutline(i.children)]);
}
