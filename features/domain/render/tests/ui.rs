//! The pixels of a page on the screen: which picture is shown, until when, and what becomes of the bytes.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use vd_contracts::{
    DocId, EngineCapabilities, EngineError, KindCapabilities, OpenDocuments, PictureItem, PictureList, RectPt, SizePt,
};
use vd_feature_documents::{DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::InteractionFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_render::ui::{PageAsk, PageOver, ShownPages, ShownThumbnails, ThumbnailsAsk};
use vd_feature_render::{Pictures, Plan, PlanParams, RenderFeature};
use vd_feature_settings::SettingsFeature;
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::FakePaged;
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};
use vd_ui_kit::paged_list::{MountedPage, PageNoun};
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::Look;

const LOOK: Look = Look { theme: AppTheme::Light, reduced_motion: false };

/// One open document of three pages; its second page cannot be drawn.
fn app() -> (TestKernel, DocId) {
    let platform = FakePlatform::default();
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    platform.files.add("/a.docx", "a.docx", &file);
    let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
    let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
    // The engine fails for one page, not for the document
    let document = FakePaged::word(3).on_render(|page, _| match page {
        1 => Err(EngineError::CorruptDocument { reason: "page".into() }),
        _ => Ok(()),
    });
    let engine = FakeEngine::default().with_capabilities(capabilities).with_open(move |_, _| Ok(document.open()));
    // The features an open needs, and the one under test
    let limits = limits_for(LimitsProfile::Desktop);
    let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
    let builder = builder.feature(DocumentsFeature::new(limits)).feature(InteractionFeature);
    let builder = builder.feature(SettingsFeature).feature(RecentsFeature).feature(RenderFeature::new(limits));
    let mut k = builder.build().unwrap();
    // Open and settled
    k.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
    let doc = k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    (k, doc)
}

fn item(index: u32, scale: f64) -> PictureItem {
    PictureItem { index, scale, area: None, step: None, is_visible: true }
}

fn tile(index: u32, scale: f64) -> PictureItem {
    PictureItem { area: Some(RectPt { x: 10.0, y: 20.0, w: 30.0, h: 40.0 }), ..item(index, scale) }
}

/// Wants these pictures and waits until they are drawn or have failed.
fn plan(k: &mut TestKernel, doc: DocId, items: &[PictureItem]) {
    let params = PlanParams { doc, list: PictureList::Pages, items: items.to_vec() };
    k.run(CommandRequest::of::<Plan>(params)).unwrap();
}

fn mounted(index: u32) -> MountedPage {
    MountedPage { index, rect: Rect::from_min_size(pos2(20.0, 20.0), vec2(300.0, 400.0)), visible: true }
}

fn ask<'a>(doc: DocId, at: &'a MountedPage, items: &'a [PictureItem]) -> PageAsk<'a> {
    PageAsk { doc, at, noun: PageNoun::Page, css_per_pt: 1.0, items, over: PageOver::default() }
}

#[test]
fn the_picture_before_stays_until_the_exact_one_is_there() {
    let ((mut k, doc), at) = (app(), mounted(0));
    let mut shown = ShownPages::default();
    let (small, large) = ([item(0, 1.0)], [item(0, 2.0)]);
    // Nothing was drawn yet, and nothing has failed
    let pixels = shown.pixels(&k.kernel.read(), &ask(doc, &at, &small), 1);
    assert!(pixels.base.is_none() && !pixels.failed);
    plan(&mut k, doc, &small);
    let first = shown.pixels(&k.kernel.read(), &ask(doc, &at, &small), 2).base.unwrap();
    shown.end_frame(2);
    // Zoomed in: the larger one is not there yet
    let stretched = shown.pixels(&k.kernel.read(), &ask(doc, &at, &large), 3).base.unwrap();
    assert!(Arc::ptr_eq(&first, &stretched));
    shown.end_frame(3);
    plan(&mut k, doc, &large);
    let second = shown.pixels(&k.kernel.read(), &ask(doc, &at, &large), 4).base.unwrap();
    assert_eq!((second.width, second.height), (first.width * 2, first.height * 2));
}

#[test]
fn a_page_that_is_no_longer_drawn_is_let_go() {
    let ((mut k, doc), at) = (app(), mounted(0));
    let (mut shown, small, large) = (ShownPages::default(), [item(0, 1.0)], [item(0, 2.0)]);
    plan(&mut k, doc, &small);
    shown.pixels(&k.kernel.read(), &ask(doc, &at, &small), 1);
    shown.end_frame(1);
    // A frame without the page; then it comes back at a scale that is not there
    shown.end_frame(2);
    assert!(shown.pixels(&k.kernel.read(), &ask(doc, &at, &large), 3).base.is_none());
    // Another page never gets the picture of this one
    shown.pixels(&k.kernel.read(), &ask(doc, &at, &small), 4);
    assert!(shown.pixels(&k.kernel.read(), &ask(doc, &mounted(2), &[item(2, 1.0)]), 4).base.is_none());
}

#[test]
fn a_page_that_cannot_be_drawn_has_failed_and_tiles_count_only_when_they_are_there() {
    let (mut k, doc) = app();
    let mut shown = ShownPages::default();
    let (bad, good) = ([item(1, 1.0)], [item(0, 1.0), tile(0, 4.0)]);
    // Planned: a failure and a page without its tile
    plan(&mut k, doc, &[bad[0], good[0]]);
    assert!(shown.pixels(&k.kernel.read(), &ask(doc, &mounted(1), &bad), 1).failed);
    let without = shown.pixels(&k.kernel.read(), &ask(doc, &mounted(0), &good), 1);
    assert!(without.base.is_some() && without.tiles.is_empty() && !without.failed);
    // The tile as well
    plan(&mut k, doc, &good);
    let with = shown.pixels(&k.kernel.read(), &ask(doc, &mounted(0), &good), 1);
    assert_eq!(with.tiles.iter().map(|(item, _)| *item).collect::<Vec<_>>(), [good[1]]);
}

#[test]
fn a_shown_page_is_a_texture_and_the_app_keeps_no_bytes_of_it() {
    let (mut k, doc) = app();
    let items = [item(0, 1.0), tile(0, 4.0), item(1, 1.0)];
    plan(&mut k, doc, &items);
    let view = k.kernel.read();
    let drawn = view.clone();
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    let mut window = Harness::builder().with_context_setup(move |ctx| ctx.set_fonts(fonts)).build_ui_state(
        move |ui, shown: &mut ShownPages| {
            for (index, items) in [(0, &items[..2]), (1, &items[2..])] {
                let at = mounted(index);
                ui.push_id(index, |ui| shown.render_shown_page(ui, LOOK, &drawn, &ask(doc, &at, items)));
            }
            shown.end_frame(ui.ctx().cumulative_frame_nr());
        },
        ShownPages::default(),
    );
    window.run_steps(3);
    // Found by the test ids of `$SRC`
    let count = |id: &str| window.query_all(by().predicate(|node| node.author_id() == Some(id))).count();
    // The page that failed has a frame and no pixels
    assert_eq!((count("page-frame"), count("page-canvas"), count("page-tile")), (2, 1, 1));
    // It says so in the colour of an error, not that it still loads
    let danger = vd_ui_kit::theme::ColorToken::Danger.color32(LOOK.theme);
    let is_error = |shape: &eframe::egui::epaint::ClippedShape| match &shape.shape {
        eframe::egui::Shape::Text(text) => text.galley.job.sections.iter().any(|part| part.format.color == danger),
        _ => false,
    };
    assert!(window.output().shapes.iter().any(is_error));
    // The pixels left the picture with the upload: another kind of texture is not made any more (RS1)
    let documents = view.slice::<OpenDocuments>().unwrap();
    let picture = view.slice::<Pictures>().unwrap().get(documents.get(doc).unwrap(), &items[0]).unwrap();
    assert!(picture.show(|_| Some(0_u8)).is_none());
}

/// The sidebar of the app, whether it is open, and how often it asked for pictures.
struct Side {
    k: TestKernel,
    shown: ShownThumbnails,
    is_open: bool,
    plans: usize,
}

fn sidebar() -> Harness<'static, Side> {
    let (k, doc) = app();
    // A window as wide as the sidebar, high enough for all three
    let sizes = vec![SizePt { w: 595.0, h: 842.0 }; 3];
    let state = Side { k, shown: ShownThumbnails::new(PictureList::Sidebar), is_open: true, plans: 0 };
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    let window = Harness::builder().with_size(vec2(240.0, 700.0));
    window.with_context_setup(move |ctx| ctx.set_fonts(fonts)).build_ui_state(
        move |ui, side: &mut Side| {
            let mut out = Vec::new();
            // The document stays open the whole time
            let ask = ThumbnailsAsk { doc, noun: PageNoun::Page, sizes: &sizes, current: 0, hidden: &[] };
            if side.is_open {
                side.shown.render_sidebar_thumbnails(ui, LOOK, &side.k.kernel.read(), &ask, &mut out);
            }
            side.shown.end_frame(&mut out);
            // As the shell does it after the frame
            for request in out {
                assert_eq!(request.id(), "render.plan");
                side.plans += 1;
                side.k.run(request).unwrap();
            }
        },
        state,
    )
}

#[test]
fn the_sidebar_asks_once_for_its_thumbnails_and_gives_them_up_when_it_closes() {
    let mut h = sidebar();
    h.run_steps(5);
    // Thumbnails wait until nothing else is drawn; a second is far longer
    h.state_mut().k.advance(Duration::from_secs(1)).unwrap();
    // One plan, though many frames were drawn; the second of the three pages cannot be drawn
    let drawn = h.state().k.kernel.read().slice::<Pictures>().unwrap().count();
    assert_eq!((h.state().plans, drawn), (1, 2));
    // Closed: told once
    h.state_mut().is_open = false;
    h.run_steps(5);
    assert_eq!(h.state().plans, 2);
    // Open again: asked for again
    h.state_mut().is_open = true;
    h.run_steps(5);
    assert_eq!(h.state().plans, 3);
}

#[test]
fn the_grid_and_the_sidebar_each_get_their_pictures() {
    let (k, doc) = app();
    let sizes = vec![SizePt { w: 595.0, h: 842.0 }; 3];
    let lists = [PictureList::Sidebar, PictureList::Grid].map(ShownThumbnails::new);
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    let builder = Harness::builder().with_size(vec2(900.0, 1200.0));
    let mut window = builder.with_context_setup(move |ctx| ctx.set_fonts(fonts)).build_ui_state(
        move |ui, (k, [side, grid], asked): &mut (TestKernel, [ShownThumbnails; 2], usize)| {
            let (view, mut out) = (k.kernel.read(), Vec::new());
            // Two lists of the same slides, one beside the other
            let ask = ThumbnailsAsk { doc, noun: PageNoun::Slide, sizes: &sizes, current: 0, hidden: &[true] };
            ui.columns(2, |columns| {
                side.render_sidebar_thumbnails(&mut columns[0], LOOK, &view, &ask, &mut out);
                grid.render_grid(&mut columns[1], LOOK, &view, &ask, &mut out);
            });
            side.end_frame(&mut out);
            grid.end_frame(&mut out);
            // As the shell does it after the frame
            *asked += out.len();
            out.into_iter().for_each(|request| drop(k.run(request).unwrap()));
        },
        (k, lists, 0),
    );
    window.run_steps(5);
    // What the show leaves out is marked for a screen reader too, in both
    for id in ["thumbnail", "slide-grid-item"] {
        let items = window.query_all(by().predicate(|node| node.author_id() == Some(id)));
        let marked: Vec<_> = items.map(|item| item.accesskit_node().data().description().is_some()).collect();
        assert_eq!(marked, [true, false, false], "{id}");
    }
    // Each asked once, and neither took the place of the other: two of three pages can be drawn, in two sizes
    window.state_mut().0.advance(Duration::from_secs(1)).unwrap();
    let drawn = window.state().0.kernel.read().slice::<Pictures>().unwrap().count();
    assert_eq!((window.state().2, drawn), (2, 4));
}
