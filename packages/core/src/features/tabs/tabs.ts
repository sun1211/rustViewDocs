// Document-tab ordering rules (pure): which tab takes over when one closes and where Ctrl+Tab goes.
// Browser-style behaviour: closing a tab selects the tab that slides into its place (its right neighbour).

/** The tab to activate after `closedId` is closed from `ids` (in tab order); `undefined` when no tab is left. */
export function pickActiveAfterClose(ids: readonly string[], closedId: string): string | undefined {
  // 1. Locate the tab; an unknown id changes nothing, so the first tab is as good as any
  const index = ids.indexOf(closedId);
  const rest = ids.filter((id) => id !== closedId);
  if (index < 0) return rest[0];
  // 2. The tab to the right moves into the closed tab's slot; the last tab falls back to its left neighbour
  return rest[Math.min(index, rest.length - 1)];
}

/** The tab `delta` steps away from `activeId`, wrapping around both ends (Ctrl+Tab is +1, Ctrl+Shift+Tab is -1). */
export function stepTab(ids: readonly string[], activeId: string | undefined, delta: number): string | undefined {
  // 1. Nothing to step through with fewer than two tabs
  if (ids.length < 2) return undefined;
  // 2. Without an active tab, forward starts at the first tab and backward at the last
  const index = activeId === undefined ? -1 : ids.indexOf(activeId);
  if (index < 0) return delta >= 0 ? ids[0] : ids[ids.length - 1];
  // 3. Modulo twice so a negative step wraps instead of going below zero
  return ids[(((index + delta) % ids.length) + ids.length) % ids.length];
}
