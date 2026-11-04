// Prefix-sum maths for virtual lists of variable-height items (thumbnails). Binary search instead of scanning.

/** Start offsets of `heights.length` items separated by `gap`; the last entry is the total height. */
export function buildOffsets(heights: ArrayLike<number>, gap: number): Float64Array {
  const offsets = new Float64Array(heights.length + 1);
  // Each item starts where the previous one ended plus the gap
  for (let i = 0; i < heights.length; i++) offsets[i + 1] = (offsets[i] ?? 0) + (heights[i] ?? 0) + gap;
  return offsets;
}

/** Index of the item containing offset `y` (clamped to the list). */
export function indexAtOffset(offsets: Float64Array, y: number): number {
  // The invariant: offsets[lo] <= y
  const n = offsets.length - 1;
  if (n <= 0) return 0;
  // Binary search for the last item that starts at or before y
  let lo = 0;
  let hi = n - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if ((offsets[mid] ?? 0) <= y) lo = mid; else hi = mid - 1;
  }
  return lo;
}

/** Items intersecting the viewport, widened by `overscan` items on each side. */
export function visibleItems(offsets: Float64Array, scrollTop: number, viewportHeight: number, overscan: number): { readonly first: number; readonly last: number } {
  // Overscan keeps neighbours mounted so a short scroll finds them ready
  const n = offsets.length - 1;
  if (n <= 0) return { first: 0, last: -1 };
  const first = Math.max(0, indexAtOffset(offsets, scrollTop) - overscan);
  const last = Math.min(n - 1, indexAtOffset(offsets, scrollTop + viewportHeight) + overscan);
  return { first, last };
}
