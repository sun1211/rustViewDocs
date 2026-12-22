//! The cases of `$SRC` `packages/core/test/features/render-plan.test.ts`.

use vd_contracts::{PageLayoutMode, RectPt, SizePt};
use vd_paged_view::LruCache;
use vd_paged_view::coordinates::{BitmapSize, bitmap_size, plan_bitmap, render_scale_for};
use vd_paged_view::layout::{PagedOptions, VisiblePages, layout_pages};
use vd_paged_view::plan::{RenderPlanInput, plan_pages};
use vd_paged_view::tiles::{needs_tiles, plan_tiles};

#[test]
fn f_core_05_renders_visible_pages_first_then_neighbours_and_cancels_pages_that_scrolled_away() {
    // Ported: packages/core/test/features/render-plan.test.ts "[F-CORE-05] renders visible pages first, then neighbours, and cancels pages that scrolled away"
    let p = plan_pages(&RenderPlanInput {
        total: 10,
        visible: VisiblePages { first: 4, last: 5 },
        buffer: 2,
        is_cached: &|i| i == 5,
        in_flight: &[0, 6],
    });
    // 5 is cached and 6 already running; 0 is far away and gets cancelled
    assert_eq!(p.render, [4, 3, 7, 2]);
    assert_eq!(p.cancel, [0]);
}

#[test]
fn f_core_05_plans_the_bitmap_a_page_covers_in_whole_device_pixels_at_the_scale_that_makes_the_engine_return_exactly_that_many()
 {
    // Ported: packages/core/test/features/render-plan.test.ts "[F-CORE-05] plans the bitmap a page covers in whole device pixels, at the scale that makes the engine return exactly that many"
    for dpr in [1.0, 1.25, 2.0, 3.0] {
        let plan = plan_bitmap(612.0, 792.0, render_scale_for(1.0, dpr));
        assert_eq!(bitmap_size(612.0, 792.0, plan.scale), BitmapSize { w: plan.w, h: plan.h });
        assert!((f64::from(plan.w) - 612.0 * render_scale_for(1.0, dpr)).abs() < 1.0);
    }
    // 612 pt at 4/3 px per pt is 816 px, not 817
    assert_eq!(plan_bitmap(612.0, 792.0, 96.0 / 72.0).w, 816);
}

#[test]
fn f_core_05_lays_pages_out_in_whole_device_pixels_sizes_positions_and_the_gap_between_pages() {
    // Ported: packages/core/test/features/render-plan.test.ts "[F-CORE-05] lays pages out in whole device pixels: sizes, positions and the gap between pages"
    let sizes = [SizePt { w: 612.0, h: 792.0 }, SizePt { w: 612.0, h: 792.0 }, SizePt { w: 595.3, h: 841.9 }];
    for dpr in [1.0, 1.5, 2.0] {
        for zoom in [0.73, 1.0, 1.37, 2.5] {
            let o = PagedOptions {
                zoom,
                gap_css: 16.0,
                viewport_width_css: 1000.0,
                mode: PageLayoutMode::Continuous,
                current: None,
                device_pixel_ratio: Some(dpr),
            };
            let l = layout_pages(&sizes, &o);
            // Every box edge lands on a device pixel
            for p in &l.pages {
                for v in [p.rect.x, p.rect.y, p.rect.w, p.rect.h] {
                    assert!((v * dpr - (v * dpr).round()).abs() < 1e-6, "{v} at dpr {dpr}");
                }
            }
            // The gap stays exactly the gap, and the page is the size of its bitmap
            let (a, b) = (l.pages[0].rect, l.pages[1].rect);
            assert!((b.y - (a.y + a.h) - 16.0).abs() < 1e-9);
            assert_eq!(a.w * dpr, f64::from(plan_bitmap(612.0, 792.0, render_scale_for(zoom, dpr)).w));
        }
    }
}

#[test]
fn f_core_05_evicts_least_recently_used_bitmaps_by_bytes() {
    // Ported: packages/core/test/features/render-plan.test.ts "[F-CORE-05] evicts least recently used bitmaps by bytes"
    let mut c: LruCache<String> = LruCache::new(10, |s| s.len() as u64);
    c.set("a", "xxxx".into());
    c.set("b", "xxxx".into());
    // Reading "a" makes "b" the least recently used
    c.get("a");
    c.set("c", "xxxx".into());
    assert_eq!([c.has("a"), c.has("b"), c.has("c")], [true, false, true]);
    // A value above the whole budget is never stored
    c.set("big", "x".repeat(50));
    assert!(!c.has("big"));
    c.trim_to(0.5);
    assert!(c.bytes() <= 5);
}

#[test]
fn f_core_05_tiles_only_the_visible_part_of_a_page_at_high_zoom() {
    // Ported: packages/core/test/features/render-plan.test.ts "[F-CORE-05] tiles only the visible part of a page at high zoom"
    // Scale 8: a 512 px tile is 64 pt; the visible 100×100 pt area needs 2×2 tiles
    assert_eq!(plan_tiles(612.0, 792.0, RectPt { x: 10.0, y: 10.0, w: 100.0, h: 100.0 }, 8.0).len(), 4);
    assert_eq!(plan_tiles(612.0, 792.0, RectPt { x: 700.0, y: 0.0, w: 10.0, h: 10.0 }, 8.0).len(), 0);
    assert!(needs_tiles(612.0, 792.0, 30.0, 16384));
}
