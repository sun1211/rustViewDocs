//! Invalid input, boundaries and the behaviours the ported cases do not reach. Expected values from `$SRC`
//! `features/{paged-view,render-plan}`, `viewer-ui/viewport.ts` and `services/render-service.ts`.

use vd_contracts::{PageLayoutMode, RectPt, SizePt};
use vd_paged_view::cache_key::cache_key;
use vd_paged_view::coordinates::{bitmap_size, snap_to_device};
use vd_paged_view::layout::{PagedOptions, VisiblePages, layout_pages, page_at, scroll_top_for, visible_range};
use vd_paged_view::plan::{RenderPlanInput, plan_pages};
use vd_paged_view::tiles::{needs_tiles, plan_tiles};
use vd_paged_view::viewport::anchored_scroll_top;
use vd_paged_view::zoom::{clamp_zoom, fit_page_zoom, next_zoom_step, previous_zoom_step};

const PAGE: SizePt = SizePt { w: 72.0, h: 144.0 };

fn options(mode: PageLayoutMode) -> PagedOptions {
    PagedOptions { zoom: 1.0, gap_css: 10.0, viewport_width_css: 300.0, mode, current: None, device_pixel_ratio: None }
}

#[test]
fn a_document_without_pages_has_an_empty_layout() {
    // Every query on it finds nothing
    let l = layout_pages(&[], &options(PageLayoutMode::Continuous));
    assert_eq!((l.pages.len(), l.width_css, l.height_css), (0, 300.0, 0.0));
    assert_eq!(visible_range(&l, 0.0, 500.0), None);
    assert_eq!(page_at(&l, 0.0), None);
    assert_eq!(scroll_top_for(&l, 0), None);
}

#[test]
fn a_current_page_past_the_end_shows_the_last_page() {
    let o = PagedOptions { current: Some(99), ..options(PageLayoutMode::Single) };
    let l = layout_pages(&[PAGE, PAGE], &o);
    assert_eq!(l.pages[0].index, 1);
    // One page with a gap above and below
    assert_eq!(l.height_css, 212.0);
}

#[test]
fn a_pixel_ratio_that_is_not_a_positive_number_is_ignored() {
    // The page is laid out as without a ratio
    for dpr in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let o = PagedOptions { device_pixel_ratio: Some(dpr), ..options(PageLayoutMode::Continuous) };
        let r = layout_pages(&[PAGE], &o).pages[0].rect;
        assert_eq!((r.x, r.w, r.h), (102.0, 96.0, 192.0), "{dpr}");
    }
}

#[test]
fn a_viewport_inside_a_gap_shows_no_page() {
    // Page 0 ends at 202 and page 1 starts at 212
    let l = layout_pages(&[PAGE, PAGE], &options(PageLayoutMode::Continuous));
    assert_eq!(visible_range(&l, 202.0, 10.0), None);
    assert_eq!(visible_range(&l, 201.0, 12.0), Some(VisiblePages { first: 0, last: 1 }));
}

#[test]
fn zoom_stays_in_bounds_for_any_number() {
    assert_eq!(clamp_zoom(f64::NAN), 1.0);
    assert_eq!(clamp_zoom(f64::INFINITY), 1.0);
    assert_eq!(clamp_zoom(0.0), 0.1);
    assert_eq!(clamp_zoom(9.0), 8.0);
    // The ends have no further step
    assert_eq!(next_zoom_step(8.0), 8.0);
    assert_eq!(previous_zoom_step(0.1), 0.1);
    // Fit page takes the tighter side: 72×144 pt is 96×192 CSS px; (416-32)/96 = 4, (416-32)/192 = 2
    assert_eq!(fit_page_zoom(PAGE, 416.0, 416.0, 16.0), 2.0);
}

#[test]
fn a_bitmap_is_at_least_one_pixel_and_snapping_takes_a_half_upwards() {
    // Halves go up also below zero, as JavaScript rounds
    let s = bitmap_size(0.0, 0.1, 1.0);
    assert_eq!((s.w, s.h), (1, 1));
    assert_eq!(snap_to_device(2.5, 1.0), 3.0);
    assert_eq!(snap_to_device(-2.5, 1.0), -2.0);
}

#[test]
fn scroll_anchoring_keeps_the_same_relative_point() {
    assert_eq!(anchored_scroll_top(100.0, 1000.0, 2000.0), 200.0);
    assert_eq!(anchored_scroll_top(100.0, 0.0, 2000.0), 0.0);
}

#[test]
fn an_empty_document_plans_nothing_and_cancels_what_runs() {
    // The largest possible range and buffer: the walk must still end
    // A running page of no document is cancelled
    let p = plan_pages(&RenderPlanInput {
        total: 0,
        visible: VisiblePages { first: 0, last: u32::MAX },
        buffer: u32::MAX,
        is_cached: &|_| false,
        in_flight: &[3],
    });
    assert_eq!((p.render, p.cancel), (vec![], vec![3]));
}

#[test]
fn neighbours_stop_at_the_first_and_last_page() {
    // Everything is visible, so no neighbour is left
    // Indices -1, -2, 3 and 4 are not requested
    let p = plan_pages(&RenderPlanInput {
        total: 3,
        visible: VisiblePages { first: 0, last: 2 },
        buffer: 2,
        is_cached: &|_| false,
        in_flight: &[],
    });
    assert_eq!(p.render, [0, 1, 2]);
}

#[test]
fn tiles_snap_to_the_grid_and_end_at_the_page_edge() {
    let tiles = plan_tiles(612.0, 792.0, RectPt { x: 600.0, y: 0.0, w: 100.0, h: 10.0 }, 8.0);
    assert_eq!(tiles, [RectPt { x: 576.0, y: 0.0, w: 36.0, h: 64.0 }]);
    // No scale, no tiles
    for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(plan_tiles(612.0, 792.0, RectPt { x: 0.0, y: 0.0, w: 10.0, h: 10.0 }, scale).is_empty(), "{scale}");
    }
}

#[test]
fn tiles_are_needed_one_pixel_past_the_side_limit_only() {
    assert!(!needs_tiles(100.0, 50.0, 10.0, 1000));
    assert!(needs_tiles(100.0, 50.0, 10.0, 999));
    assert!(needs_tiles(50.0, 100.0, 10.0, 999));
}

#[test]
fn cache_keys_tell_scale_view_tile_and_step_apart() {
    // Scale with six decimals, tile corner with one
    assert_eq!(cache_key("d1", 3, 96.0 / 72.0, "light", None, None), "d1:3:1.333333:light");
    let tile = RectPt { x: 64.0, y: 128.25, w: 64.0, h: 64.0 };
    assert_eq!(cache_key("d1", 0, 8.0, "", Some(&tile), None), "d1:0:8.000000:@64.0,128.2");
    assert_eq!(cache_key("d1", 0, 1.0, "v", None, Some(2)), "d1:0:1.000000:v#2");
}

#[test]
fn the_cover_lines_up_with_the_right_hand_page_below_it() {
    // Pages of 96 px with a gap of 10: the spread is 202 wide, centred in 300
    let l = layout_pages(&[PAGE, PAGE, PAGE], &options(PageLayoutMode::Facing));
    let x: Vec<f64> = l.pages.iter().map(|p| p.rect.x).collect();
    // The cover skips the empty left slot and the gap
    assert_eq!(x, [155.0, 49.0, 155.0]);
}
