//! Card P4-02 Test 2: ranges never leave the bounds; `plan_bitmap` gives whole pixels at 1×, 1.25×, 1.5× and 2×.

use proptest::prelude::*;
use vd_contracts::{PageLayoutMode, RectPt, SizePt};
use vd_paged_view::coordinates::{bitmap_size, plan_bitmap, render_scale_for};
use vd_paged_view::layout::{PagedOptions, VisiblePages, layout_pages, visible_range};
use vd_paged_view::plan::{RenderPlanInput, plan_pages};
use vd_paged_view::tiles::plan_tiles;

fn mode() -> impl Strategy<Value = PageLayoutMode> {
    prop_oneof![Just(PageLayoutMode::Continuous), Just(PageLayoutMode::Single), Just(PageLayoutMode::Facing)]
}

proptest! {
    #[test]
    fn the_visible_pages_are_pages_of_the_layout(
        heights in prop::collection::vec(10.0f64..2000.0, 0..40),
        mode in mode(),
        scroll in -1000.0f64..100_000.0,
        viewport in 0.0f64..3000.0,
    ) {
        let sizes: Vec<SizePt> = heights.iter().map(|&h| SizePt { w: 600.0, h }).collect();
        let o = PagedOptions { zoom: 1.0, gap_css: 16.0, viewport_width_css: 900.0, mode, current: Some(7), device_pixel_ratio: Some(1.5) };
        let l = layout_pages(&sizes, &o);
        if let Some(r) = visible_range(&l, scroll, viewport) {
            prop_assert!(r.first <= r.last && (r.last as usize) < sizes.len());
            prop_assert!(l.pages.iter().any(|p| p.index == r.first));
        }
    }

    #[test]
    fn planned_and_cancelled_pages_stay_inside_their_lists(
        total in 0u32..50, first in 0u32..100, span in 0u32..100, buffer in 0u32..100,
        running in prop::collection::vec(0u32..100, 0..8),
    ) {
        let visible = VisiblePages { first, last: first + span };
        let p = plan_pages(&RenderPlanInput { total, visible, buffer, is_cached: &|_| false, in_flight: &running });
        prop_assert!(p.render.iter().all(|&n| n < total && !running.contains(&n)));
        prop_assert!(p.cancel.iter().all(|n| running.contains(n)));
        // No page is requested twice
        let mut unique = p.render.clone();
        unique.sort_unstable();
        unique.dedup();
        prop_assert_eq!(unique.len(), p.render.len());
    }

    #[test]
    fn tiles_stay_on_the_page(
        w in 1.0f64..2000.0, h in 1.0f64..2000.0, x in -500.0f64..2500.0, y in -500.0f64..2500.0,
        vw in 0.0f64..400.0, vh in 0.0f64..400.0, scale in 0.5f64..16.0,
    ) {
        for t in plan_tiles(w, h, RectPt { x, y, w: vw, h: vh }, scale) {
            prop_assert!(t.x >= 0.0 && t.y >= 0.0 && t.w > 0.0 && t.h > 0.0);
            prop_assert!(t.x + t.w <= w + 1e-9 && t.y + t.h <= h + 1e-9);
        }
    }

    #[test]
    fn a_planned_bitmap_is_whole_pixels_at_the_common_pixel_ratios(
        w in 1.0f64..3000.0, h in 1.0f64..3000.0, zoom in 0.1f64..8.0,
        dpr in prop::sample::select(vec![1.0, 1.25, 1.5, 2.0]),
    ) {
        let scale = render_scale_for(zoom, dpr);
        let plan = plan_bitmap(w, h, scale);
        // The engine's rounding of the planned scale is the planned size, less than a pixel above the wanted one
        let size = bitmap_size(w, h, plan.scale);
        prop_assert_eq!((size.w, size.h), (plan.w, plan.h));
        prop_assert!((f64::from(plan.w) - w * scale).abs() < 1.0);
        prop_assert!((f64::from(plan.h) - h * scale).abs() < 1.0);
        // The page box in device pixels is that whole number
        let o = PagedOptions { zoom, gap_css: 16.0, viewport_width_css: 800.0, mode: PageLayoutMode::Continuous, current: None, device_pixel_ratio: Some(dpr) };
        let r = layout_pages(&[SizePt { w, h }], &o).pages[0].rect;
        prop_assert!((r.w * dpr - f64::from(plan.w)).abs() < 1e-6);
        prop_assert!((r.h * dpr - f64::from(plan.h)).abs() < 1e-6);
    }
}
