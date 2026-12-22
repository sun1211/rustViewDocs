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
    todo!()
}
