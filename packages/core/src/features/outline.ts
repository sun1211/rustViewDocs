import type { OutlineItem } from "../domain/models.js";

export interface FlatHeading { title: string; level: number; index: number }

/** Builds a tree from a flat heading list; a jump of several levels nests under the nearest parent. */
export function buildOutlineTree(flat: FlatHeading[]): OutlineItem[] {
  // Tree roots; `stack` holds the chain of open parents from the shallowest to the deepest
  const root: OutlineItem[] = [];
  const stack: OutlineItem[] = [];
  for (const h of flat) {
    const item: OutlineItem = { title: h.title, index: h.index, level: h.level, children: [] };
    // Pop every open item at the same or deeper level: the new heading is a sibling of the first shallower one
    while (stack.length && stack[stack.length - 1]!.level >= h.level) stack.pop();
    // Attach to the nearest open parent, or to the root when none is shallower
    (stack.length ? stack[stack.length - 1]!.children : root).push(item);
    stack.push(item);
  }
  return root;
}

export function flattenOutline(items: OutlineItem[]): OutlineItem[] {
  return items.flatMap((i) => [i, ...flattenOutline(i.children)]);
}
