//! Selecting text with the pointer on two pages, as the window sees it.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::sync::Arc;

use eframe::egui::{Event, Modifiers, PointerButton, Pos2, Rect, Ui, pos2, vec2};
use egui_kittest::Harness;
use vd_contracts::{DocId, EngineCapabilities, KindCapabilities, OpenDocuments, Pos, RectPt, TextRun};
use vd_feature_documents::{DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::InteractionFeature;
use vd_feature_notifications::NotificationsFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_selection::ui::{PagePlace, TextPointer, selection_on};
use vd_feature_selection::{Selected, Selection, SelectionFeature};
use vd_feature_settings::SettingsFeature;
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::FakePaged;
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};
use vd_ui_kit::paged_list::{MountedPage, PageLink, PageNoun, PageView, render_page};
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::Look;

const LOOK: Look = Look { theme: AppTheme::Light, reduced_motion: false };
/// The text of a page begins at (72, 72) and each character is 6 points wide; here a point is two pixels.
const CSS_PER_PT: f64 = 2.0;

struct Screen {
    k: TestKernel,
    doc: DocId,
    pointer: TextPointer,
    /// The pages that are drawn, by number.
    pages: Vec<u32>,
    asked: usize,
    link: Option<usize>,
}

type Window = Harness<'static, Screen>;

fn rect_of(page: u32) -> Rect {
    // Two pages of 200 x 100 points below one another
    Rect::from_min_size(pos2(10.0, 10.0 + 220.0 * page as f32), vec2(400.0, 200.0))
}

/// The place of a character boundary on the screen, in the middle of the line.
fn character(page: u32, offset: u32) -> Pos2 {
    rect_of(page).min + vec2(144.0 + 12.0 * offset as f32, 156.0)
}

fn window() -> Window {
    let platform = FakePlatform::default();
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    platform.files.add("/a.docx", "a.docx", &file);
    // Two pages: "page 0" and "page 1"
    let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
    let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
    let engine = FakeEngine::default().with_capabilities(capabilities);
    let engine = engine.with_open(|_, _| Ok(FakePaged::word(2).open()));
    // What an open needs, and the feature under test
    let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
    let builder = builder.feature(DocumentsFeature::new(limits_for(LimitsProfile::Desktop)));
    let builder = builder.feature(InteractionFeature).feature(SettingsFeature).feature(RecentsFeature);
    let mut k = builder.feature(NotificationsFeature).feature(SelectionFeature).build().unwrap();
    k.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
    let doc = k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    // Both pages are in view at first
    let screen = Screen { k, doc, pointer: TextPointer::default(), pages: vec![0, 1], asked: 0, link: None };
    let mut window = Harness::builder().with_size(vec2(500.0, 460.0)).with_step_dt(0.02).build_ui_state(draw, screen);
    window.run_steps(2);
    window
}

/// One frame as the app draws it, and then the commands it asked for.
fn draw(ui: &mut Ui, screen: &mut Screen) {
    let view = screen.k.kernel.read();
    let text = [TextRun {
        rect: RectPt { x: 72.0, y: 72.0, w: 36.0, h: 12.0 },
        text: "page".into(),
        edges_pt: vec![],
        turn: None,
    }];
    // Over the first two characters of page 0
    let link = PageLink { rect: RectPt { x: 72.0, y: 40.0, w: 12.0, h: 12.0 }, name: "page".into() };
    let mut out = Vec::new();
    // As the list calls it for each page
    for &page in &screen.pages {
        let (rect, selection) = (rect_of(page), selection_on(&view, screen.doc, page));
        let shown = PageView {
            noun: PageNoun::Page,
            css_per_pt: CSS_PER_PT,
            base: None,
            failed: false,
            tiles: &[],
            selection: &selection,
            hits: &[],
            current_hit: None,
            links: std::slice::from_ref(&link),
            text: Some(&text),
        };
        // Pages have ids of their own in the list
        let at = MountedPage { index: page, rect, visible: true };
        let done = ui.push_id(page, |ui| render_page(ui, LOOK, &at, &shown)).inner;
        screen.link = screen.link.or(done.link);
        screen.pointer.see(PagePlace { page, rect, css_per_pt: CSS_PER_PT }, done.text.as_ref());
    }
    screen.pointer.end_frame(ui, &view, screen.doc, &mut out);
    // The view is let go before the state changes
    drop(view);
    // As the shell does it after the frame
    for request in out {
        screen.asked += 1;
        assert!(screen.k.run(request).unwrap()[0].result.is_ok());
    }
}

fn move_to(window: &mut Window, at: Pos2) {
    window.event(Event::PointerMoved(at));
    window.run_steps(2);
}

fn button(window: &mut Window, at: Pos2, pressed: bool) {
    window.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    window.run_steps(2);
}

/// Presses at one place and moves to another, without letting go.
fn drag(window: &mut Window, from: Pos2, to: Pos2) {
    move_to(window, from);
    button(window, from, true);
    move_to(window, to);
}

fn selected(window: &Window) -> Option<(Pos, Pos)> {
    let screen = window.state();
    // Cells are of sheets
    match screen.k.kernel.read().document::<Selected>(screen.doc).unwrap().selection {
        Some(Selection::Text { anchor, focus }) => Some((anchor, focus)),
        _ => None,
    }
}

fn pos(page: u32, offset: u32) -> Pos {
    Pos { page, run: 0, offset }
}

#[test]
fn a_drag_selects_from_where_the_button_went_down() {
    let mut window = window();
    drag(&mut window, character(0, 1), character(0, 4));
    assert_eq!(selected(&window), Some((pos(0, 1), pos(0, 4))));
    // The highlight is on this page alone
    let screen = window.state();
    let on = |page: u32| selection_on(&screen.k.kernel.read(), screen.doc, page).len();
    assert_eq!((on(0), on(1)), (1, 0));
    // Backwards past the beginning
    move_to(&mut window, character(0, 0) - vec2(60.0, 0.0));
    assert_eq!(selected(&window), Some((pos(0, 1), pos(0, 0))));
}

#[test]
fn a_drag_goes_on_over_other_pages_also_when_its_first_page_is_gone() {
    let mut window = window();
    drag(&mut window, character(0, 2), character(1, 3));
    assert_eq!(selected(&window), Some((pos(0, 2), pos(1, 3))));
    // Scrolled away while the button is down
    window.state_mut().pages = vec![1];
    move_to(&mut window, character(1, 5));
    assert_eq!(selected(&window), Some((pos(0, 2), pos(1, 5))));
}

#[test]
fn a_pointer_that_rests_or_whose_button_is_up_asks_nothing() {
    let mut window = window();
    drag(&mut window, character(0, 0), character(0, 3));
    let asked = window.state().asked;
    // Else the window would be drawn for ever
    window.run_steps(5);
    assert_eq!(window.state().asked, asked);
    // Up: the pointer moves on and the selection stays
    button(&mut window, character(0, 3), false);
    move_to(&mut window, character(0, 6));
    assert_eq!((window.state().asked, selected(&window)), (asked, Some((pos(0, 0), pos(0, 3)))));
}

#[test]
fn a_click_on_the_page_selects_nothing_any_more() {
    let mut window = window();
    // The end of a drag is no click
    drag(&mut window, character(0, 0), character(0, 3));
    button(&mut window, character(0, 3), false);
    assert!(selected(&window).is_some());
    // Anywhere on a page
    let at = rect_of(1).center();
    move_to(&mut window, at);
    button(&mut window, at, true);
    button(&mut window, at, false);
    assert_eq!(selected(&window), None);
}

#[test]
fn a_link_over_the_text_takes_the_click_and_leaves_the_drag() {
    let mut window = window();
    // In the middle of the link
    let link = rect_of(0).min + vec2(150.0, 90.0);
    move_to(&mut window, link);
    button(&mut window, link, true);
    button(&mut window, link, false);
    assert_eq!((window.state().link, window.state().asked), (Some(0), 0));
    // The text below it can still be selected from here
    window.state_mut().link = None;
    drag(&mut window, link, character(0, 5));
    button(&mut window, character(0, 5), false);
    assert_eq!((window.state().link, selected(&window).map(|(_, focus)| focus)), (None, Some(pos(0, 5))));
}
