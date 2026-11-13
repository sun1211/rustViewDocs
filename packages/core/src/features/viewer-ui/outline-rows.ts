// The outline as the list a UI draws: a flat list of the visible rows, and which row holds the page being read.
import type { OutlineItem } from "../../domain/index.js";

/** A visible row of the flattened outline. */
export interface OutlineRow {
  readonly key: string;
  readonly title: string;
  readonly level: number;
  readonly target: OutlineItem["target"];
  readonly expandable: boolean;
  readonly expanded: boolean;
}

/** Flattens the outline to the rows that are visible given the collapsed set (levels are capped at 3 like the design). */
export function flattenOutlineRows(items: readonly OutlineItem[], collapsed: ReadonlySet<string>, prefix = "", depth = 0): readonly OutlineRow[] {
  const rows: OutlineRow[] = [];
  items.forEach((item, i) => {
    // The key is the path of positions: stable while the outline does not change
    const key = `${prefix}${i}`;
    const expandable = item.children.length > 0;
    const expanded = !collapsed.has(key);
    rows.push({ key, title: item.title, level: Math.min(3, depth + 1), target: item.target, expandable, expanded });
    // Children of a collapsed heading are not listed; recursion depth follows the outline's own bounded depth
    if (expandable && expanded && depth < 8) rows.push(...flattenOutlineRows(item.children, collapsed, `${key}.`, depth + 1));
  });
  return rows;
}

/** The outline row holding the current page: the last heading at or before it. */
export function activeOutlineKey(rows: readonly OutlineRow[], current: number): string | undefined {
  let key: string | undefined;
  for (const row of rows) {
    // Rows are in document order, so the last one not past the current page is the section being read
    if (row.target.index <= current) key = row.key;
  }
  return key;
}
