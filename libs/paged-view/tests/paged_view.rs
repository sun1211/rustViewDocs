//! The cases of `$SRC` `packages/core/test/features/paged-view.test.ts`.

use vd_contracts::{PageLayoutMode, PointPx, RectPt, RectPx, SizePt};
use vd_paged_view::coordinates::{BitmapSize, bitmap_size, px_to_pt, rect_pt_to_px, render_scale_for};
use vd_paged_view::layout::{PagedOptions, VisiblePages, layout_pages, page_at, scroll_top_for, visible_range};
use vd_paged_view::zoom::{FIT_MARGIN_CSS, fit_width_zoom, next_zoom_step, previous_zoom_step};

/// Ten 72×144 pt pages: at zoom 1 each is 96×192 CSS px.
fn sizes() -> Vec<SizePt> {
    vec![SizePt { w: 72.0, h: 144.0 }; 10]
}

/// Zoom 1, 10 px gaps and no pixel ratio.
fn options(mode: PageLayoutMode, viewport_width_css: f64) -> PagedOptions {
    PagedOptions { zoom: 1.0, gap_css: 10.0, viewport_width_css, mode, current: None, device_pixel_ratio: None }
}

#[test]
fn f_core_05_stacks_pages_in_continuous_mode_with_gaps_and_centres_them() {
    // Ported: packages/core/test/features/paged-view.test.ts "[F-CORE-05] stacks pages in continuous mode with gaps and centres them"
    let l = layout_pages(&sizes(), &options(PageLayoutMode::Continuous, 300.0));
    let r = l.pages[0].rect;
    assert_eq!((r.x, r.y, r.w, r.h), (102.0, 10.0, 96.0, 192.0));
    assert_eq!(l.pages[1].rect.y, 212.0);
    assert_eq!(l.height_css, 10.0 + 10.0 * 202.0);
}

#[test]
fn f_core_05_finds_the_visible_range_by_binary_search_and_handles_empty_viewports() {
    // Ported: packages/core/test/features/paged-view.test.ts "[F-CORE-05] finds the visible range by binary search and handles empty viewports"
    let l = layout_pages(&sizes(), &options(PageLayoutMode::Continuous, 300.0));
    assert_eq!(visible_range(&l, 0.0, 100.0), Some(VisiblePages { first: 0, last: 0 }));
    assert_eq!(visible_range(&l, 200.0, 300.0), Some(VisiblePages { first: 0, last: 2 }));
    // Past the end there is nothing to draw
    assert_eq!(visible_range(&l, 1e9, 100.0), None);
    assert_eq!(page_at(&l, 215.0), Some(1));
    assert_eq!(scroll_top_for(&l, 3), Some(10.0 + 3.0 * 202.0));
}

#[test]
fn f_core_05_puts_the_cover_alone_on_the_right_in_facing_mode() {
    // Ported: packages/core/test/features/paged-view.test.ts "[F-CORE-05] puts the cover alone on the right in facing mode"
    let l = layout_pages(&sizes(), &options(PageLayoutMode::Facing, 100.0));
    assert!(l.pages[0].rect.x > l.pages[1].rect.x);
    assert_eq!(l.pages[1].rect.y, l.pages[2].rect.y);
}

#[test]
fn f_core_05_shows_only_the_current_page_in_single_mode() {
    // Ported: packages/core/test/features/paged-view.test.ts "[F-CORE-05] shows only the current page in single mode"
    let o = PagedOptions { current: Some(4), ..options(PageLayoutMode::Single, 300.0) };
    let placed: Vec<u32> = layout_pages(&sizes(), &o).pages.iter().map(|p| p.index).collect();
    assert_eq!(placed, [4]);
}

#[test]
fn f_core_05_converts_points_and_pixels_in_one_place() {
    // Ported: packages/core/test/features/paged-view.test.ts "[F-CORE-05] converts points and pixels in one place"
    // Zoom 1 at device ratio 2: 1 pt = 96/72 × 2 device px
    assert!((render_scale_for(1.0, 2.0) - 2.6667).abs() < 0.0005);
    assert_eq!(bitmap_size(612.0, 792.0, 0.5), BitmapSize { w: 306, h: 396 });
    let p = px_to_pt(PointPx { x: 20.0, y: 40.0 }, 2.0);
    assert_eq!((p.x, p.y), (10.0, 20.0));
    assert_eq!(
        rect_pt_to_px(RectPt { x: 1.0, y: 2.0, w: 3.0, h: 4.0 }, 2.0),
        RectPx { x: 2.0, y: 4.0, w: 6.0, h: 8.0 }
    );
}

#[test]
fn f_core_09_steps_and_fits_zoom_within_bounds() {
    // Ported: packages/core/test/features/paged-view.test.ts "[F-CORE-09] steps and fits zoom within bounds"
    assert_eq!(next_zoom_step(1.0), 1.25);
    assert_eq!(previous_zoom_step(1.0), 0.75);
    assert_eq!(fit_width_zoom(SizePt { w: 72.0, h: 72.0 }, 1e6, FIT_MARGIN_CSS), 8.0);
}

#[test]
fn f_core_05_a_page_that_fits_the_width_never_makes_the_content_wider_than_the_viewport_at_any_pixel_ratio() {
    // Ported: packages/core/test/features/paged-view.test.ts "[F-CORE-05] a page that fits the width never makes the content wider than the viewport, at any pixel ratio"
    // `zoomForFit("width", …)` of `$SRC` is the width fit of the one page; the fit modes belong to P4-04
    let page = SizePt { w: 612.0, h: 792.0 };
    let gap = 16.0;
    let mut rounded_up = 0;
    for dpr in [1.0, 1.25, 1.5, 2.0, 2.5] {
        for width in 700..=1400 {
            let width = f64::from(width);
            let o = PagedOptions {
                zoom: fit_width_zoom(page, width, FIT_MARGIN_CSS),
                gap_css: gap,
                device_pixel_ratio: Some(dpr),
                ..options(PageLayoutMode::Continuous, width)
            };
            let l = layout_pages(&[page], &o);
            // Counts where rounding really made the page need more than the viewport
            let rect = l.pages[0].rect;
            if rect.w + gap * 2.0 > width + 1e-9 {
                rounded_up += 1;
            }
            // No horizontal scrollbar, and the page keeps its margins on both sides
            assert_eq!(l.width_css, width, "{width} px at {dpr}x");
            assert!(rect.x >= gap - 1.0 / dpr);
            assert!(rect.x + rect.w <= width - gap + 1.0 / dpr);
        }
    }
    assert!(rounded_up > 100, "the sweep includes widths where the page rounds up: {rounded_up}");
}

#[test]
fn f_core_05_content_wider_than_the_viewport_by_a_clear_margin_still_scrolls_sideways_in_every_layout_mode() {
    // At 200 % a Letter page is far wider than 1000 px
    // Ported: packages/core/test/features/paged-view.test.ts "[F-CORE-05] content wider than the viewport by a clear margin still scrolls sideways, in every layout mode"
    let page = SizePt { w: 612.0, h: 792.0 };
    for mode in [PageLayoutMode::Continuous, PageLayoutMode::Single, PageLayoutMode::Facing] {
        let o = PagedOptions {
            zoom: 2.0,
            gap_css: 16.0,
            current: Some(1),
            device_pixel_ratio: Some(1.5),
            ..options(mode, 1000.0)
        };
        assert!(layout_pages(&[page, page, page], &o).width_css > 1000.0, "{mode:?}");
    }
    // Narrow pages in a wide viewport: the viewport is the minimum
    let o = PagedOptions {
        zoom: 0.5,
        gap_css: 16.0,
        device_pixel_ratio: Some(1.5),
        ..options(PageLayoutMode::Continuous, 1000.0)
    };
    assert_eq!(layout_pages(&[page], &o).width_css, 1000.0);
}

#[test]
fn f_core_05_without_a_pixel_ratio_the_unit_is_one_css_px_an_excess_under_one_px_counts_as_fitting_one_over_does_not() {
    // Ported: packages/core/test/features/paged-view.test.ts "[F-CORE-05] without a pixel ratio the unit is one CSS px: an excess under one px counts as fitting, one over does not"
    // A 96 px wide page with 10 px gaps needs 116 px
    let one = [SizePt { w: 72.0, h: 144.0 }];
    assert_eq!(layout_pages(&one, &options(PageLayoutMode::Continuous, 115.5)).width_css, 115.5);
    assert_eq!(layout_pages(&one, &options(PageLayoutMode::Continuous, 114.0)).width_css, 116.0);
}
