//! The texture painter, the page list and the thumbnails (card P5-04). The pixel tests draw with the graphics card, or
//! its software stand-in, and read the picture back.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::accesskit::Role;
use eframe::egui::{
    Color32, CornerRadius, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Rect, TextureHandle, TouchPhase,
    Ui, Vec2, ViewportId, pos2, vec2,
};
use egui_kittest::kittest::{NodeT, Queryable, by};
use egui_kittest::{Harness, Node};
use vd_contracts::{Bitmap, PageLayoutMode, RectCss, RectPt, SizePt, TextRun};
use vd_paged_view::layout::{PagedLayout, PagedOptions, layout_pages};
use vd_ui_kit::paged_list::{
    MountedPage, PageLink, PageNoun, PageShown, PageTile, PageView, PagedList, PagedViewport, ScrollRequest,
    render_page, render_paged_list, room_without_bars, tiled_part,
};
use vd_ui_kit::painter::{Picture, exact_rect, fit_rect, paint_picture, upload};
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::thumbnails::{ThumbnailList, ThumbnailsShown, render_thumbnails, thumbnail_scale};
use vd_ui_kit::widgets::Look;

const LIGHT: Look = Look { theme: AppTheme::Light, reduced_motion: false };
const A4: SizePt = SizePt { w: 595.0, h: 842.0 };
/// CSS px per point at zoom 1.
const CSS_PER_PT: f64 = 96.0 / 72.0;
const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

fn bitmap(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Bitmap {
    let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let rgba: Vec<u8> = pixels.flat_map(|(x, y)| pixel(x, y)).collect();
    Bitmap { width, height, rgba: Arc::from(rgba) }
}

/// Black and white by turns: any filter, stretch or shift shows at once.
fn checker(x: u32, y: u32) -> [u8; 4] {
    if (x + y).is_multiple_of(2) { BLACK } else { WHITE }
}

/// Another colour at each place, so that pixels from a wrong place are noticed as well.
fn ramp(x: u32, y: u32) -> [u8; 4] {
    [(x % 251) as u8, (y % 241) as u8, ((x / 251 + y / 241) * 40 % 256) as u8, 255]
}

fn harness<'a, S: 'a>(size: Vec2, scale: f32, state: S, app: impl FnMut(&mut Ui, &mut S) + 'a) -> Harness<'a, S> {
    harness_with(0.02, size, scale, state, app)
}

/// With another time between two frames, in seconds.
fn harness_with<'a, S: 'a>(
    step_dt: f32,
    size: Vec2,
    scale: f32,
    state: S,
    app: impl FnMut(&mut Ui, &mut S) + 'a,
) -> Harness<'a, S> {
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    // No window: the frames come when a test asks for them
    let mut harness = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(scale)
        .with_step_dt(step_dt)
        .with_context_setup(move |ctx| ctx.set_fonts(fonts))
        .build_ui_state(app, state);
    // The fonts are there from the second frame on
    harness.run_steps(3);
    harness
}

fn all<'h, S>(harness: &'h Harness<'_, S>, id: &'h str) -> Vec<Node<'h>> {
    harness.query_all(by().predicate(move |node| node.author_id() == Some(id))).collect()
}

/// Uploads a bitmap in the first frame and keeps it.
fn once<'t>(ui: &Ui, slot: &'t mut Option<TextureHandle>, bitmap: &Bitmap) -> &'t TextureHandle {
    slot.get_or_insert_with(|| upload(ui.ctx(), "test", bitmap).unwrap())
}

/// The screen pixels that differ from the bitmap whose first pixel is at `corner`.
fn differing<S>(harness: &mut Harness<'_, S>, bitmap: &Bitmap, corner: [u32; 2]) -> usize {
    let screen = harness.render().unwrap();
    // The whole bitmap must be on the screen, or the comparison would say little
    assert!(corner[0] + bitmap.width <= screen.width() && corner[1] + bitmap.height <= screen.height());
    let at = |x: u32, y: u32| ((y * bitmap.width + x) * 4) as usize;
    // Pixel by pixel, all four channels
    let places = (0..bitmap.height).flat_map(|y| (0..bitmap.width).map(move |x| (x, y)));
    places
        .filter(|&(x, y)| screen.get_pixel(corner[0] + x, corner[1] + y).0 != bitmap.rgba[at(x, y)..at(x, y) + 4])
        .count()
}

/// Draws a bitmap at a place that is no whole pixel and counts the wrong pixels.
fn wrong_pixels(scale: f32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> usize {
    let picture = bitmap(301, 203, pixel);
    let shown = picture.clone();
    // Scrolling stops anywhere
    let corner = pos2(10.3, 7.6);
    // The page behind it has another colour
    let mut h = harness(vec2(400.0, 300.0), scale, None, move |ui, slot| {
        let texture = once(ui, slot, &shown);
        let rect = exact_rect(texture, corner, ui.pixels_per_point());
        paint_picture(ui.painter(), Picture { texture, rect }, CornerRadius::ZERO);
    });
    let first = [(corner.x * scale).round() as u32, (corner.y * scale).round() as u32];
    differing(&mut h, &picture, first)
}

#[test]
fn painter_a_checkerboard_reads_back_pixel_by_pixel_at_every_display_scale() {
    // 100 %, 200 % and 150 %, where a point is no whole number of pixels
    for scale in [1.0, 2.0, 1.5] {
        assert_eq!(wrong_pixels(scale, checker), 0, "checkerboard at {scale}");
        assert_eq!(wrong_pixels(scale, ramp), 0, "ramp at {scale}");
    }
}

#[test]
fn painter_a_corner_between_two_pixels_goes_to_the_nearest_one() {
    let texel = bitmap(3, 2, checker);
    let mut h = harness(vec2(100.0, 100.0), 1.5, None, move |ui, rect: &mut Option<Rect>| {
        let texture = upload(ui.ctx(), "test", &texel).unwrap();
        // 15.45 and 11.4 pixels; the size is that of the bitmap
        *rect = Some(exact_rect(&texture, pos2(10.3, 7.6), 1.5));
    });
    h.step();
    let rect = h.state().unwrap();
    // Back in device pixels
    assert!(
        (rect.min * 1.5 - pos2(15.0, 11.0)).length() < 0.001 && (rect.size() * 1.5 - vec2(3.0, 2.0)).length() < 0.001
    );
}

#[test]
fn painter_a_bitmap_that_egui_would_stop_the_program_for_is_refused() {
    let mut h = harness(vec2(100.0, 100.0), 1.0, Vec::new(), |ui, taken: &mut Vec<bool>| {
        let side = u32::try_from(ui.input(|input| input.max_texture_side)).unwrap();
        let of = |width: u32, height: u32, bytes: usize| Bitmap { width, height, rgba: vec![255; bytes].into() };
        // As large as it may be, and one pixel more in each direction
        let row = side as usize * 4;
        let bitmaps = [of(side, 1, row), of(side + 1, 1, row + 4), of(1, side + 1, row + 4)];
        // Bytes that do not fit the size, no pixels, and a size whose bytes cannot be counted
        let broken = [of(2, 2, 15), of(2, 2, 17), of(0, 4, 0), of(u32::MAX, u32::MAX, 4)];
        *taken = bitmaps.iter().chain(&broken).map(|bitmap| upload(ui.ctx(), "test", bitmap).is_some()).collect();
    });
    h.step();
    assert_eq!(*h.state(), [true, false, false, false, false, false, false]);
}

#[test]
fn painter_a_half_transparent_bitmap_is_mixed_with_what_is_below() {
    let half = bitmap(40, 40, |_, _| [100, 0, 0, 128]);
    let mut h = harness(vec2(100.0, 100.0), 1.0, None, move |ui, slot| {
        // A white page below the bitmap
        ui.painter().rect_filled(ui.ctx().content_rect(), CornerRadius::ZERO, Color32::WHITE);
        let texture = once(ui, slot, &half);
        let rect = exact_rect(texture, pos2(10.0, 10.0), 1.0);
        paint_picture(ui.painter(), Picture { texture, rect }, CornerRadius::ZERO);
    });
    // Straight alpha: half of a dark red and half of the white below it
    let [r, g, b, _] = h.render().unwrap().get_pixel(30, 30).0;
    assert!(r.abs_diff(177) <= 1 && g.abs_diff(127) <= 1 && b.abs_diff(127) <= 1, "{r} {g} {b}");
}

#[test]
fn painter_a_bitmap_of_another_zoom_is_stretched_over_the_page() {
    let small = bitmap(50, 50, ramp);
    let mut h = harness(vec2(300.0, 300.0), 1.5, Vec::new(), move |ui, rects| {
        let texture = upload(ui.ctx(), "test", &small).unwrap();
        // 50 pixels are 33.3 points: the first area is as large, the second is that of a larger zoom
        let exact = Rect::from_min_size(pos2(10.0, 10.0), Vec2::splat(50.0 / 1.5));
        let larger = Rect::from_min_size(pos2(10.0, 10.0), Vec2::splat(100.0));
        *rects = [exact, larger].map(|area| (area, fit_rect(&texture, area, 1.5))).to_vec();
    });
    h.step();
    // Either way it covers the area
    for (area, shown) in h.state() {
        assert!((area.min - shown.min).length() < 0.01 && (area.max - shown.max).length() < 0.01, "{area} {shown}");
    }
}

#[test]
fn paged_a_bitmap_that_was_rounded_up_is_not_squeezed() {
    // Places in pixels for a bitmap of 50 by 50. Its size was rounded up, so up to a pixel more than the place is right
    let cases = [(50.0, true), (49.7, true), (49.29, true), (49.01, true), (49.0, false), (51.0, false)];
    for scale in [1.0, 1.25, 2.0] {
        let mut h = harness(Vec2::splat(200.0), scale, Vec::new(), move |ui, rects: &mut Vec<Vec2>| {
            let texture = upload(ui.ctx(), "bitmap", &bitmap(50, 50, |_, _| BLACK)).unwrap();
            let place = |pixels: f32| Rect::from_min_size(pos2(10.0, 10.0), vec2(50.0, pixels) / scale);
            *rects = cases.map(|(pixels, _)| fit_rect(&texture, place(pixels), scale).size() * scale).to_vec();
        });
        h.step();
        // As it is, or stretched over the place when it is that of another size
        for ((pixels, is_exact), shown) in cases.iter().zip(h.state()) {
            let expected = if *is_exact { 50.0 } else { *pixels };
            assert!((shown.y - expected).abs() < 0.01, "{pixels} at {scale}: {shown}");
        }
    }
}

/// A list of A4 pages, what it was asked for and what it showed.
struct Pages {
    layout: PagedLayout,
    request: Option<ScrollRequest>,
    shown: Option<PagedViewport>,
    drawn: Vec<MountedPage>,
}

fn layout(count: usize, zoom: f64) -> PagedLayout {
    // The numbers of the app: 16 px between the pages
    let options = PagedOptions {
        zoom,
        gap_css: 16.0,
        viewport_width_css: 900.0,
        mode: PageLayoutMode::Continuous,
        current: None,
        device_pixel_ratio: Some(1.0),
    };
    // All pages alike, so their places are easy to reckon
    layout_pages(&vec![A4; count], &options)
}

fn list(count: usize, look: Look) -> Harness<'static, Pages> {
    list_at(count, look, 1.0)
}

/// The same on a display of another scale.
fn list_at(count: usize, look: Look, scale: f32) -> Harness<'static, Pages> {
    list_with(0.02, count, look, scale)
}

fn list_with(step_dt: f32, count: usize, look: Look, scale: f32) -> Harness<'static, Pages> {
    // Nothing is asked for at first
    let pages = Pages { layout: layout(count, 1.0), request: None, shown: None, drawn: Vec::new() };
    harness_with(step_dt, vec2(900.0, 700.0), scale, pages, move |ui, pages| {
        pages.drawn.clear();
        let list = PagedList { document: "doc", layout: &pages.layout, request: pages.request, arrows_scroll: true };
        pages.shown = Some(render_paged_list(ui, look, &list, &mut |_, page| pages.drawn.push(*page)));
    })
}

/// Asks for a page. The nonce makes each request a new one.
fn go(h: &mut Harness<'_, Pages>, page: u32, nonce: u64, offset_css: Option<f64>, smooth: bool) {
    h.state_mut().request = Some(ScrollRequest { page, nonce, offset_css, smooth });
    h.run_steps(2);
}

fn shown<'h>(h: &'h Harness<'_, Pages>) -> &'h PagedViewport {
    h.state().shown.as_ref().unwrap()
}

fn wheel(h: &mut Harness<'_, Pages>, notches: f32, modifiers: Modifiers) {
    // Lines are what a wheel reports; a notch is one
    let event = Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        source: MouseWheelSource::Wheel,
        delta: vec2(0.0, notches),
        phase: TouchPhase::Move,
        modifiers,
    };
    // The keys held down belong to the event and to the state
    h.event_modifiers(event, modifiers);
}

#[test]
fn paged_a_list_of_ten_thousand_pages_mounts_six_at_most() {
    let mut h = list(10_000, LIGHT);
    // At the start, where two pages meet, in the middle and at the end
    for (nonce, page, offset) in [(1, 0, None), (2, 1, Some(0.0)), (3, 5_000, Some(0.0)), (4, 9_999, None)] {
        go(&mut h, page, nonce, offset, false);
        let (drawn, mounted) = (h.state().drawn.clone(), &shown(&h).mounted);
        assert!((1..=6).contains(&drawn.len()), "{} pages at {page}", drawn.len());
        // What is drawn is what is told, and the page asked for is among it, in view
        assert_eq!(&drawn.iter().map(|page| page.index).collect::<Vec<_>>(), mounted);
        assert!(drawn.iter().any(|at| at.index == page && at.visible), "{page} {mounted:?}");
    }
}

#[test]
fn paged_every_page_lies_on_whole_pixels_also_far_down_a_long_document() {
    let mut h = list(10_000, LIGHT);
    go(&mut h, 9_000, 1, None, false);
    h.hover_at(pos2(400.0, 300.0));
    // A turn that ends between two pixels
    wheel(&mut h, -0.37, Modifiers::NONE);
    h.run_steps(20);
    let drawn = &h.state().drawn;
    // Neighbours are one page and one gap apart: 1123 and 16 pixels
    for pair in drawn.windows(2) {
        assert!((pair[1].rect.min.y - pair[0].rect.min.y - 1139.0).abs() < 0.01, "{drawn:?}");
    }
    assert!(drawn.iter().all(|page| page.rect.min.y.fract().abs() < 0.001 && page.rect.min.x.fract().abs() < 0.001));
}

#[test]
fn paged_every_page_lies_on_whole_pixels_at_one_and_a_half() {
    let mut h = list_at(10, LIGHT, 1.5);
    go(&mut h, 3, 1, None, false);
    // A page and a gap are 1708.5 pixels here, so every second page would start between two of them
    assert!(h.state().drawn.len() > 1);
    for page in &h.state().drawn {
        // Corner in device pixels
        let pixels = page.rect.min * 1.5;
        assert!((pixels - pixels.round()).length() < 0.01, "{page:?}");
    }
}

#[test]
fn paged_a_request_scrolls_once_and_a_new_one_again() {
    let mut h = list(100, LIGHT);
    // The top of page 10 (index 9), with the gap above it
    go(&mut h, 9, 1, None, false);
    let top = h.state().layout.pages[9].rect.y;
    assert_eq!(shown(&h).view.y, top - 16.0);
    assert_eq!(shown(&h).state.current, Some(9));
    // The user scrolls on; the same request does not pull them back
    h.hover_at(pos2(400.0, 300.0));
    wheel(&mut h, -5.0, Modifiers::NONE);
    h.run_steps(40);
    let there = shown(&h).view.y;
    assert!(there > top, "{there}");
    h.run_steps(5);
    assert_eq!(shown(&h).view.y, there);
    // The same page with another nonce does; a search hit stands a third down the viewport
    go(&mut h, 9, 2, Some(500.0), false);
    let view = shown(&h).view;
    assert!((view.y - (top + 500.0 - view.h / 3.0)).abs() < 0.01, "{view:?}");
}

#[test]
fn paged_a_smooth_request_moves_there_and_jumps_with_reduced_motion() {
    let tops = |look: Look| {
        let mut h = list(100, look);
        h.state_mut().request = Some(ScrollRequest { page: 3, nonce: 1, offset_css: None, smooth: true });
        // Every place it goes through
        let places: Vec<f64> = (0..40)
            .map(|_| {
                h.step();
                shown(&h).view.y
            })
            .collect();
        (places, h.state().layout.pages[3].rect.y - 16.0)
    };
    // Some frames lie between the start and the end
    let (moving, target) = tops(LIGHT);
    assert!(moving.iter().any(|&top| top > 0.0 && top < target - 1.0), "{moving:?}");
    assert!((moving[39] - target).abs() < 0.5, "{} {target}", moving[39]);
    // Without motion it is there from the first frame on
    let (still, target) = tops(Look { reduced_motion: true, ..LIGHT });
    assert!(still.iter().all(|&top| (top - target).abs() < 0.5), "{still:?}");
}

#[test]
fn paged_a_new_scroll_ends_a_glide_in_every_frame_of_it() {
    // The new one jumps, or glides as well
    for (is_smooth, frames) in [false, true]
        .into_iter()
        .flat_map(|is_smooth| [0, 5, 20].into_iter().chain(40..50).map(move |n| (is_smooth, n)))
    {
        // So many frames that a short glide has one less than a pixel before its end
        let mut h = list_with(1.0 / 160.0, 100, LIGHT, 1.0);
        go(&mut h, 0, 1, Some(500.0), true);
        // Before it moves, on its way, one frame before its end, and at rest
        h.run_steps(frames);
        go(&mut h, 20, 2, None, is_smooth);
        h.run_steps(100);
        // Not where the first one led
        let target = h.state().layout.pages[20].rect.y - 16.0;
        assert!(
            (shown(&h).view.y - target).abs() < 0.5,
            "{} after {frames} frames, smooth: {is_smooth}",
            shown(&h).view.y
        );
    }
}

#[test]
fn paged_the_same_place_stays_in_view_when_the_zoom_changes() {
    let mut h = list(50, LIGHT);
    go(&mut h, 20, 1, Some(400.0), false);
    let share = |h: &Harness<'_, Pages>| shown(h).view.y / h.state().layout.height_css;
    let before = share(&h);
    // In the very frame of the change, so that nothing jumps
    h.state_mut().layout = layout(50, 2.0);
    h.step();
    assert!((share(&h) - before).abs() < 1e-5, "{} {before}", share(&h));
    // Fewer pages than before: it stops at the end instead of showing nothing
    h.state_mut().layout = layout(1, 0.5);
    h.step();
    assert_eq!(shown(&h).mounted, [0]);
}

#[test]
fn paged_ctrl_and_wheel_zoom_and_do_not_scroll() {
    let mut h = list(50, LIGHT);
    // A gesture counts for the list under the pointer
    h.hover_at(pos2(400.0, 300.0));
    h.step();
    assert_eq!(shown(&h).zoom_by, None);
    // The factors of the frames the gesture is spread over
    wheel(&mut h, 1.0, Modifiers::COMMAND);
    let mut factor = 1.0;
    for _ in 0..40 {
        h.step();
        factor *= shown(&h).zoom_by.unwrap_or(1.0);
    }
    assert!(factor > 1.1, "{factor}");
    assert_eq!(shown(&h).view.y, 0.0);
    // Without Ctrl it scrolls and does not zoom
    wheel(&mut h, -1.0, Modifiers::NONE);
    h.run_steps(40);
    assert_eq!(shown(&h).zoom_by, None);
    assert!(shown(&h).view.y > 0.0);
}

#[test]
fn paged_a_list_at_rest_asks_for_no_frame() {
    let mut h = list(50, LIGHT);
    go(&mut h, 20, 1, None, true);
    // Long after the last movement
    h.run_steps(60);
    let delays: Vec<_> = h.output().viewport_output.values().map(|output| output.repaint_delay).collect();
    assert!(delays.iter().all(|delay| *delay == std::time::Duration::MAX), "{delays:?}");
}

/// One page of 90 x 60 points at 96 dpi: 120 x 80 pixels at (20, 20) of the window.
fn page<'a>(view: impl Fn(&mut Ui, &MountedPage) -> PageShown + 'a) -> Harness<'a, Option<usize>> {
    // Page 3, wholly in view
    harness(vec2(200.0, 150.0), 1.0, None, move |ui, activated| {
        let rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(120.0, 80.0));
        *activated = activated.or(view(ui, &MountedPage { index: 2, rect, visible: true }).link);
    })
}

const EMPTY: PageView<'static> = PageView {
    noun: PageNoun::Page,
    css_per_pt: CSS_PER_PT,
    base: None,
    failed: false,
    tiles: &[],
    selection: &[],
    hits: &[],
    current_hit: None,
    links: &[],
    text: None,
};

#[test]
fn paged_a_page_without_pixels_says_that_it_loads_or_failed() {
    let texts = |failed: bool, noun: PageNoun| {
        let h = page(move |ui, at| render_page(ui, LIGHT, at, &PageView { failed, noun, ..EMPTY }));
        let frame = all(&h, "page-frame");
        assert_eq!(frame.len(), 1);
        // The text and the colour it is drawn in
        let drawn = h.output().shapes.iter().find_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Text(text) => {
                Some((text.galley.text().to_owned(), text.galley.job.sections[0].format.color))
            }
            _ => None,
        });
        // The name of the page is read out in both cases
        (frame[0].accesskit_node().label().unwrap(), drawn.unwrap())
    };
    // A page that loads, and a slide that failed
    let grey = Color32::from_rgb(0x80, 0x86, 0x8B);
    assert_eq!(texts(false, PageNoun::Page), ("Page 3".into(), ("Loading page 3…".into(), grey)));
    let danger = vd_ui_kit::theme::ColorToken::Danger.color32(AppTheme::Light);
    assert_eq!(texts(true, PageNoun::Slide), ("Slide 3".into(), ("Loading slide 3…".into(), danger)));
}

/// The pixel of the page box at (x, y).
fn page_pixel<S>(h: &mut Harness<'_, S>, x: u32, y: u32) -> [u8; 4] {
    h.render().unwrap().get_pixel(20 + x, 20 + y).0
}

fn near(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2)
}

#[test]
fn paged_search_hits_colour_the_paper_and_leave_the_text_black() {
    // White paper with a black stripe over the lower half of both hits
    let paper = bitmap(120, 80, |_, y| if (20..30).contains(&y) { BLACK } else { WHITE });
    let texture = std::cell::RefCell::new(None);
    let mut h = page(move |ui, at| {
        let mut slot = texture.borrow_mut();
        let base = once(ui, &mut slot, &paper);
        // 7.5 points are 10 pixels: from (10, 10) and from (60, 10), both 30 x 20
        let hits = [7.5, 45.0].map(|x| RectPt { x, y: 7.5, w: 22.5, h: 15.0 });
        render_page(ui, LIGHT, at, &PageView { base: Some(base), hits: &hits, current_hit: Some(1), ..EMPTY })
    });
    // #FFF475 at 60 % and #FF9632 at 75 %, both multiplied with white
    assert!(near(page_pixel(&mut h, 25, 15), [255, 248, 172, 255]), "{:?}", page_pixel(&mut h, 25, 15));
    assert!(near(page_pixel(&mut h, 75, 15), [255, 176, 101, 255]), "{:?}", page_pixel(&mut h, 75, 15));
    // The text is as black as before, and the paper beside the hits as white
    assert_eq!(page_pixel(&mut h, 25, 25), BLACK);
    assert_eq!(page_pixel(&mut h, 75, 25), BLACK);
    assert_eq!(page_pixel(&mut h, 50, 15), WHITE);
    assert_eq!((all(&h, "search-hit").len(), all(&h, "search-hit-current").len()), (1, 1));
}

#[test]
fn paged_a_hit_does_not_move_the_pixels_below_it() {
    // At 150 % and at places that are no whole pixels, every second pixel must stay black
    let paper = bitmap(180, 120, checker);
    let mut h = harness(vec2(200.0, 150.0), 1.5, None, move |ui, slot| {
        let base = once(ui, slot, &paper);
        let rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(120.0, 80.0));
        let hits = [RectPt { x: 7.9, y: 7.3, w: 31.1, h: 22.7 }];
        let at = MountedPage { index: 0, rect, visible: true };
        render_page(ui, LIGHT, &at, &PageView { base: Some(base), hits: &hits, ..EMPTY });
    });
    // The hit makes white yellow, and nothing else
    let screen = h.render().unwrap();
    let places = (0..120).flat_map(|y| (0..180).map(move |x| (x, y)));
    let wrong = places.filter(|&(x, y)| (screen.get_pixel(30 + x, 30 + y).0 == BLACK) != (checker(x, y) == BLACK));
    assert_eq!(wrong.count(), 0);
}

#[test]
fn paged_selected_text_has_the_blue_layer() {
    let mut h = page(|ui, at| {
        let selection = [RectPt { x: 7.5, y: 7.5, w: 22.5, h: 15.0 }];
        render_page(ui, LIGHT, at, &PageView { selection: &selection, ..EMPTY })
    });
    // #2559E8 at 40 % over white
    assert!(near(page_pixel(&mut h, 15, 13), [168, 189, 246, 255]), "{:?}", page_pixel(&mut h, 15, 13));
    assert_eq!(page_pixel(&mut h, 100, 13), WHITE);
}

#[test]
fn paged_tiles_lie_pixel_by_pixel_over_the_stretched_page() {
    // The page is 180 x 120 pixels at 150 %; its bitmap is half as large, the tile covers it from (90, 60) on
    let (blurred, sharp) = (bitmap(90, 60, |_, _| [200, 200, 200, 255]), bitmap(90, 60, checker));
    let expected = sharp.clone();
    let mut h = harness(vec2(200.0, 150.0), 1.5, (None, None), move |ui, (base, tile)| {
        let rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(120.0, 80.0));
        let (base, texture) = (once(ui, base, &blurred), once(ui, tile, &sharp));
        let tiles = [PageTile { texture, x_pt: 45.0, y_pt: 30.0, scale: 2.0 }];
        let at = MountedPage { index: 0, rect, visible: true };
        render_page(ui, LIGHT, &at, &PageView { base: Some(base), tiles: &tiles, ..EMPTY });
    });
    assert_eq!(differing(&mut h, &expected, [30 + 90, 30 + 60]), 0);
    // Beside the tile the stretched bitmap is seen, up to the corner of the page
    let screen = h.render().unwrap();
    assert_eq!(screen.get_pixel(31, 31).0, [200, 200, 200, 255]);
    assert_eq!(screen.get_pixel(30 + 88, 30 + 58).0, [200, 200, 200, 255]);
    assert_eq!((all(&h, "page-canvas").len(), all(&h, "page-tile").len()), (1, 1));
}

#[test]
fn paged_the_text_is_there_to_read_and_takes_no_focus() {
    let run = |y: f64, text: &str| {
        let rect = RectPt { x: 7.5, y, w: 45.0, h: 15.0 };
        TextRun { rect, text: text.to_owned(), edges_pt: Vec::new(), turn: None }
    };
    let runs = [run(7.5, "First line"), run(30.0, "second line")];
    let link = PageLink { rect: RectPt { x: 60.0, y: 7.5, w: 15.0, h: 15.0 }, name: "page".into() };
    let mut h = page(move |ui, at| {
        render_page(ui, LIGHT, at, &PageView { text: Some(&runs), links: std::slice::from_ref(&link), ..EMPTY })
    });
    // Line by line, each at its place
    let nodes = all(&h, "text-run");
    assert_eq!(
        nodes.iter().filter_map(|run| run.accesskit_node().value()).collect::<Vec<_>>(),
        ["First line", "second line"]
    );
    assert_eq!(nodes[1].rect(), Rect::from_min_size(pos2(30.0, 60.0), vec2(60.0, 20.0)));
    // Not drawn: the picture of the page has the letters already
    let is_text = |clipped: &eframe::egui::epaint::ClippedShape| matches!(&clipped.shape, eframe::egui::Shape::Text(text) if text.galley.text().contains("line"));
    assert!(!h.output().shapes.iter().any(is_text));
    // Tab goes to the link at once
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert!(all(&h, "page-link")[0].accesskit_node().is_focused());
}

#[test]
fn paged_a_link_answers_to_a_click_and_to_the_keyboard() {
    let links = || {
        let link = |x: f64, name: &str| PageLink { rect: RectPt { x, y: 7.5, w: 22.5, h: 15.0 }, name: name.into() };
        [link(7.5, "https://example.com"), link(45.0, "page")]
    };
    let make = || page(move |ui, at| render_page(ui, LIGHT, at, &PageView { links: &links(), ..EMPTY }));
    let mut h = make();
    let nodes = all(&h, "page-link");
    // Read out as what they are
    assert_eq!(nodes[0].accesskit_node().role(), Role::Link);
    assert_eq!(nodes[0].accesskit_node().label().as_deref(), Some("https://example.com"));
    assert_eq!(nodes[1].rect(), Rect::from_min_size(pos2(80.0, 30.0), vec2(30.0, 20.0)));
    // The second one with the mouse
    nodes[1].click();
    h.run_steps(2);
    assert_eq!(*h.state(), Some(1));
    // A new window: the first link by the keyboard
    let mut h = make();
    all(&h, "page-link")[0].focus();
    h.step();
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(*h.state(), Some(0));
}

#[test]
fn paged_only_the_part_of_a_page_in_view_is_tiled() {
    let page = RectCss { x: 100.0, y: 50.0, w: 9000.0, h: 9000.0 };
    let size = SizePt { w: 900.0, h: 900.0 };
    // Ten CSS px per point; the window stands at (1000, 2000) of the content
    let view = RectCss { x: 1000.0, y: 2000.0, w: 800.0, h: 600.0 };
    let part = tiled_part(page, size, view, 10.0).unwrap();
    // Steps of 128: from 896 and 1920, a margin of 128 on each side, less the corner of the page
    assert_eq!(part, RectPt { x: 66.8, y: 174.2, w: part.w, h: part.h });
    assert!((part.w - 105.6).abs() < 1e-9 && (part.h - 85.6).abs() < 1e-9, "{part:?}");
    // A short scroll changes nothing
    assert_eq!(tiled_part(page, size, RectCss { x: 1010.0, y: 2030.0, ..view }, 10.0), Some(part));
    // Clipped to the page at its corner, and nothing far below it
    let corner = tiled_part(page, size, RectCss { x: 0.0, y: 0.0, ..view }, 10.0).unwrap();
    assert_eq!((corner.x, corner.y), (0.0, 0.0));
    assert_eq!(tiled_part(page, size, RectCss { x: 0.0, y: 9500.0, ..view }, 10.0), None);
}

/// The thumbnails of A4 pages.
struct Thumbs {
    count: usize,
    current: u32,
    noun: PageNoun,
    hidden: Vec<bool>,
    selected: Vec<u32>,
    shown: ThumbnailsShown,
}

fn thumbs(noun: PageNoun, scale: f32, bitmap: Option<Bitmap>) -> Harness<'static, Thumbs> {
    let state =
        Thumbs { count: 10_000, current: 0, noun, hidden: Vec::new(), selected: Vec::new(), shown: Default::default() };
    // The texture lives as long as the window
    let slot = std::cell::RefCell::new(None);
    // The sidebar is 248 px wide
    harness(vec2(248.0, 600.0), scale, state, move |ui, state| {
        let sizes = vec![A4; state.count];
        let list = ThumbnailList {
            document: "doc",
            noun: state.noun,
            sizes: &sizes,
            current: state.current,
            hidden: &state.hidden,
        };
        // The same bitmap stands for every page
        let mut slot = slot.borrow_mut();
        let texture = bitmap.as_ref().map(|bitmap| once(ui, &mut slot, bitmap));
        state.shown = render_thumbnails(ui, LIGHT, &list, &|_| texture);
        state.selected.extend(state.shown.selected);
    })
}

fn wanted(h: &Harness<'_, Thumbs>) -> Vec<u32> {
    h.state().shown.wanted.iter().map(|thumb| thumb.index).collect()
}

/// Draws until nothing is due any more, as the window does it, and counts the frames.
fn frames_until_rest(h: &mut Harness<'_, Thumbs>) -> u32 {
    let mut frames = 0;
    // Something that never rests would go on for ever
    while frames < 100 {
        h.step();
        frames += 1;
        // The next frame is not due soon: this was the last one
        if h.output().viewport_output[&ViewportId::ROOT].repaint_delay > Duration::from_secs(1) {
            break;
        }
    }
    frames
}

// Ported: $SRC packages/ui-dom/test/render-counts.test.tsx "[F-UI-18] twenty scroll events within one frame render the
// thumbnail list once, and it shows the last position" (counted in frames, README L9)
#[test]
fn f_ui_18_many_turns_of_the_wheel_in_one_frame_cost_as_much_as_one_long_turn() {
    // As a touchpad reports them, all before the next frame; `egui` lets the list glide to its new place
    let turned = |turns: usize, pixels: f32| {
        let mut h = thumbs(PageNoun::Page, 1.0, None);
        h.event(Event::PointerMoved(pos2(100.0, 300.0)));
        h.run_steps(3);
        let turn = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            source: MouseWheelSource::Trackpad,
            delta: vec2(0.0, -pixels),
            phase: TouchPhase::Move,
            modifiers: Modifiers::NONE,
        };
        h.input_mut().events.extend(vec![turn; turns]);
        // How often the list is drawn, and what it shows in the end
        (frames_until_rest(&mut h), wanted(&h))
    };
    // The same way in one turn and in twenty: only the way counts, not the number of events
    let (one, twenty) = (turned(1, 8000.0), turned(20, 400.0));
    assert_eq!(twenty, one);
    // 8,000 px further down there are other pages, and the glide has an end
    let (frames, shown) = twenty;
    assert!(frames < 40 && shown.first().is_some_and(|first| (30..50).contains(first)), "{frames} {shown:?}");
}

#[test]
fn paged_thumbnails_are_wanted_at_the_pixels_they_cover_on_the_screen() {
    // A page is 120 px wide, a slide 200; at 150 % that is 180 and 300 pixels
    for (noun, scale, pixels) in
        [(PageNoun::Page, 1.0, 120.0), (PageNoun::Page, 1.5, 180.0), (PageNoun::Slide, 1.5, 300.0)]
    {
        let h = thumbs(noun, scale, None);
        let first = h.state().shown.wanted[0];
        assert_eq!((first.index, (first.scale * A4.w).ceil()), (0, pixels), "{noun:?} at {scale}");
    }
    // A page without a width has no scale
    assert_eq!(thumbnail_scale(SizePt { w: 0.0, h: 10.0 }, 120.0, 1.0), None);
}

#[test]
fn paged_a_thumbnail_reads_back_pixel_by_pixel_in_an_odd_column() {
    let picture = bitmap(180, 255, checker);
    let mut h = thumbs(PageNoun::Page, 1.5, Some(picture.clone()));
    let place = all(&h, "thumbnail")[0].rect();
    // In the middle of the column, rounded down to a pixel, 6 px below the top of the item
    let left = ((place.center().x - 60.0) * 1.5).floor() as u32;
    let top = ((place.top() + 6.0) * 1.5).round() as u32;
    // Below the round corners; four rows further down the pattern is the same
    let inner = Bitmap { height: 200, ..picture };
    assert_eq!(differing(&mut h, &inner, [left, top + 4]), 0);
}

#[test]
fn paged_a_thumbnail_that_scrolled_away_is_not_wanted_any_more() {
    let mut h = thumbs(PageNoun::Page, 1.0, None);
    // Three in view (each is 202 px high) and three below them
    assert_eq!(wanted(&h), (0..6).collect::<Vec<_>>());
    // A long scroll, a hundred thumbnails far
    h.hover_at(pos2(100.0, 300.0));
    let event = Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        source: MouseWheelSource::Wheel,
        delta: vec2(0.0, -20_000.0),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
    };
    h.event(event);
    h.run_steps(60);
    let later = wanted(&h);
    assert!(later[0] > 80 && later.len() <= 10, "{later:?}");
}

#[test]
fn paged_the_thumbnail_of_the_page_being_read_is_scrolled_into_view() {
    let mut h = thumbs(PageNoun::Page, 1.0, None);
    // Wholly inside the window
    let seen = |h: &Harness<'_, Thumbs>| {
        let name = format!("Page {}", h.state().current + 1);
        let place =
            all(h, "thumbnail").iter().find(|node| node.accesskit_node().label() == Some(name.clone())).map(Node::rect);
        place.is_some_and(|rect| rect.top() >= 0.0 && rect.bottom() <= 600.0)
    };
    // Far below, one further, and back above
    for page in [5_000, 5_001, 20] {
        h.state_mut().current = page;
        h.run_steps(2);
        assert!(seen(&h), "{page}");
    }
    // The user scrolls away and is not pulled back
    h.hover_at(pos2(100.0, 300.0));
    h.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        source: MouseWheelSource::Wheel,
        delta: vec2(0.0, -3_000.0),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(60);
    assert!(!seen(&h));
}

#[test]
fn paged_a_thumbnail_is_chosen_by_click_and_key_and_tells_which_one_is_current() {
    let mut h = thumbs(PageNoun::Slide, 1.0, None);
    h.state_mut().count = 2;
    h.state_mut().current = 1;
    h.run_steps(2);
    // Two slides, the second one is shown
    let nodes = all(&h, "thumbnail");
    // The current one is marked for a screen reader
    let selected: Vec<_> = nodes.iter().map(|node| node.accesskit_node().is_selected()).collect();
    assert_eq!(selected, [Some(false), Some(true)]);
    assert_eq!(nodes[0].accesskit_node().label().as_deref(), Some("Slide 1"));
    nodes[0].click();
    h.run_steps(2);
    assert_eq!(h.state().selected, [0]);
    // The other one by the keyboard
    all(&h, "thumbnail")[1].focus();
    h.step();
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state().selected, [0, 1]);
}

#[test]
fn paged_only_a_hidden_slide_has_the_eye() {
    let shapes = |hidden: Vec<bool>| {
        let mut h = thumbs(PageNoun::Slide, 1.0, None);
        h.state_mut().count = 2;
        h.state_mut().hidden = hidden;
        h.run_steps(2);
        h.output().shapes.len()
    };
    // The list may be shorter than the slides
    let none = shapes(Vec::new());
    assert_eq!(shapes(vec![false, false]), none);
    // One eye is as many shapes each time
    let one = shapes(vec![false, true]);
    assert!(one > none);
    assert_eq!(shapes(vec![true, true]) - one, one - none);
}

#[test]
fn paged_an_empty_document_shows_nothing_and_does_not_fail() {
    let mut h = list(0, LIGHT);
    // A page that is not there is asked for
    go(&mut h, 3, 1, None, false);
    assert_eq!((shown(&h).mounted.len(), shown(&h).state.current), (0, None));
    // The same for the thumbnails
    let mut h = thumbs(PageNoun::Page, 1.0, None);
    h.state_mut().count = 0;
    h.run_steps(2);
    assert_eq!(h.state().shown, ThumbnailsShown::default());
}

#[test]
fn a_request_for_a_place_scrolls_to_exactly_that_place() {
    // A list of 20 pages in a window of 700; the place is where the content of the viewport starts
    let sizes = vec![A4; 20];
    let options = PagedOptions {
        zoom: 1.0,
        gap_css: 16.0,
        viewport_width_css: 900.0,
        mode: PageLayoutMode::Continuous,
        current: None,
        device_pixel_ratio: Some(1.0),
    };
    let layout = layout_pages(&sizes, &options);
    for (nonce, top) in [(1, 5000.0), (2, 0.0), (3, 12_345.0)] {
        let mut harness = harness(vec2(900.0, 700.0), 1.0, 0.0, |ui, seen: &mut f64| {
            let height = f64::from(room_without_bars(ui.available_size(), &layout).y);
            let request = ScrollRequest::to_top(&layout, top, height, nonce, false);
            let list = PagedList { document: "d", layout: &layout, request, arrows_scroll: true };
            *seen = render_paged_list(ui, LIGHT, &list, &mut |_, _| {}).view.y;
        });
        // The scroll shows one frame later
        harness.run_steps(2);
        assert!((*harness.state() - top).abs() < 0.01, "{top}: {}", harness.state());
    }
    // Nothing is placed yet
    assert_eq!(ScrollRequest::to_top(&layout_pages(&[], &options), 10.0, 700.0, 1, false), None);
}

#[test]
fn paged_the_pages_stand_still_after_a_jump_in_a_document_that_has_grown() {
    // At the end of a short document, then the layout is four times as high
    let mut h = list(4, LIGHT);
    go(&mut h, 3, 1, None, false);
    h.state_mut().layout = layout(16, 1.0);
    go(&mut h, 12, 2, None, false);
    let there = shown(&h).view.y;
    assert_eq!(there, h.state().layout.pages[12].rect.y - 16.0);
    // A spring back would go on for seconds
    h.run_steps(20);
    assert_eq!(shown(&h).view.y, there);
}

#[test]
fn paged_the_arrow_keys_scroll_only_after_a_click_on_the_list() {
    let mut h = list(20, LIGHT);
    // Nothing has the focus yet
    h.key_press(Key::ArrowDown);
    h.run_steps(3);
    assert_eq!(shown(&h).view.y, 0.0);
    // A click gives the list the focus, and the keys stay with it
    h.hover_at(pos2(400.0, 300.0));
    h.drag_at(pos2(400.0, 300.0));
    h.drop_at(pos2(400.0, 300.0));
    h.run_steps(2);
    // 40 points for each press
    for _ in 0..3 {
        h.key_press(Key::ArrowDown);
        h.run_steps(2);
    }
    assert_eq!(shown(&h).view.y, 120.0);
    h.key_press(Key::ArrowUp);
    h.run_steps(3);
    assert_eq!(shown(&h).view.y, 80.0);
}

#[test]
fn paged_the_room_of_the_scroll_bar_is_kept_whether_it_shows_or_not() {
    // The window has a margin of 8 points on each side
    let (width, height) = (884.0, 684.0);
    let room = |count: usize, zoom: f64| {
        let options = PagedOptions {
            zoom,
            gap_css: 16.0,
            viewport_width_css: width - 15.0,
            mode: PageLayoutMode::Continuous,
            current: None,
            device_pixel_ratio: Some(1.0),
        };
        let mut h = list(count, LIGHT);
        h.state_mut().layout = layout_pages(&vec![A4; count], &options);
        h.run_steps(2);
        (shown(&h).view.w, shown(&h).view.h)
    };
    // Many pages scroll, one small page does not: a fit to the width must not change between them
    assert_eq!((room(20, 1.0), room(1, 0.2)), ((width - 15.0, height), (width - 15.0, height)));
    // Pages that are wider than the room have a second bar below them
    assert_eq!(room(20, 3.0), (width - 15.0, height - 15.0));
}
