// Which pages to render, in what order, and which in-flight renders to cancel (architect §7.2 step 2).

/** Inputs for planning one viewport. */
export interface RenderPlanInput {
  readonly total: number;
  readonly visible: { readonly first: number; readonly last: number };
  /** Neighbours to prefetch on each side. */
  readonly buffer: number;
  readonly isCached: (index: number) => boolean;
  /** Pages currently being rendered. */
  readonly inFlight: readonly number[];
}

/** Ordered render requests plus the in-flight pages that are no longer wanted. */
export interface RenderPlan { readonly render: readonly number[]; readonly cancel: readonly number[] }

/** Visible pages first (top to bottom), then neighbours nearest-first; cached pages are skipped. */
export function planRender(i: RenderPlanInput): RenderPlan {
  const out: number[] = [];
  const want = new Set<number>();
  // Only valid, uncached indexes are worth requesting; remember every wanted index for the cancel set
  const push = (n: number): void => {
    if (n < 0 || n >= i.total) return;
    want.add(n);
    if (!i.isCached(n) && !i.inFlight.includes(n)) out.push(n);
  };
  // 1. Visible pages: the user is looking at these
  for (let n = i.visible.first; n <= i.visible.last; n++) push(n);
  // 2. Neighbours alternating below/above so a short scroll finds them ready
  for (let d = 1; d <= i.buffer; d++) { push(i.visible.last + d); push(i.visible.first - d); }
  // 3. Anything in flight that scrolled out of the wanted window is cancelled
  return { render: out, cancel: i.inFlight.filter((n) => !want.has(n)) };
}

/** Quantises a render scale so tiny zoom changes reuse cached bitmaps (steps of ~6 %). */
export function scaleBucket(scale: number): number {
  // Logarithmic buckets: 16 per doubling
  return Math.pow(2, Math.round(Math.log2(Math.max(scale, 1e-3)) * 16) / 16);
}
