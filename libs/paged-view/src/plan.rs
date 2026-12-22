//! Which pages to render, in what order, and which running renders to cancel (`$SRC` `render-plan/plan.ts`).

use crate::layout::VisiblePages;
use std::collections::HashSet;

/// Inputs for planning one viewport.
pub struct RenderPlanInput<'a> {
    pub total: u32,
    pub visible: VisiblePages,
    /// Neighbours to prefetch on each side.
    pub buffer: u32,
    pub is_cached: &'a dyn Fn(u32) -> bool,
    /// Pages being rendered now.
    pub in_flight: &'a [u32],
}

/// Ordered render requests and the running pages that are no longer wanted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderPlan {
    pub render: Vec<u32>,
    pub cancel: Vec<u32>,
}

/// Visible pages first (top to bottom), then neighbours nearest first; cached and running pages are skipped.
#[must_use]
pub fn plan_pages(input: &RenderPlanInput<'_>) -> RenderPlan {
    let mut render = Vec::new();
    let mut wanted = HashSet::new();
    let running: HashSet<u32> = input.in_flight.iter().copied().collect();
    // Only valid indexes are wanted; each wanted one is remembered for the cancel set
    let mut push = |n: i64| {
        let Some(n) = u32::try_from(n).ok().filter(|n| *n < input.total) else { return };
        wanted.insert(n);
        if !(input.is_cached)(n) && !running.contains(&n) {
            render.push(n);
        }
    };
    let (first, last) = (i64::from(input.visible.first), i64::from(input.visible.last));
    // 1. Visible pages: the user is looking at these. The walk stops at the last page of the document
    for n in first..=last.min(i64::from(input.total) - 1) {
        push(n);
    }
    // 2. Neighbours alternating below and above, so a short scroll finds them ready
    for d in 1..=i64::from(input.buffer.min(input.total)) {
        push(last + d);
        push(first - d);
    }
    // 3. Anything running that left the wanted window is cancelled
    let cancel = input.in_flight.iter().copied().filter(|n| !wanted.contains(n)).collect();
    RenderPlan { render, cancel }
}
