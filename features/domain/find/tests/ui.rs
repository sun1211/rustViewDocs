//! The find bar with the real kernel: typing, stepping, its marks on the pages, and the keys of the screen.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use vd_contracts::{DocId, EngineCapabilities, EngineDocument, KindCapabilities, OpenDocuments, SheetVisibility};
use vd_feature_documents::{DocumentsFeature, Open as OpenFile, OpenParams};
use vd_feature_find::ui::{FindVm, PageHits, cell_hits, find_vm, hits_on, render_find_bar, request_of};
use vd_feature_find::{FindFeature, TYPING_PAUSE};
use vd_feature_interaction::InteractionFeature;
use vd_feature_notifications::NotificationsFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_selection::SelectionFeature;
use vd_feature_settings::SettingsFeature;
use vd_feature_sheet::SheetFeature;
use vd_feature_view::{View, ViewFeature, Viewport, ViewportParams};
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{FakePaged, FakeSheet};
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};
use vd_ui_kit::Intents;
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::Look;
use vd_viewer_model::screen_commands::PagedAction;

const LOOK: Look = Look { theme: AppTheme::Light, reduced_motion: false };

struct Screen {
    k: TestKernel,
    doc: DocId,
}

impl Screen {
    fn vm(&self) -> Option<FindVm> {
        find_vm(&self.k.kernel.read(), self.doc)
    }

    fn hits(&self, page: u32) -> PageHits {
        hits_on(&self.k.kernel.read(), self.doc, page)
    }

    /// How many marks a page has, and which of them is the current one.
    fn marks(&self, page: u32) -> (usize, Option<usize>) {
        let hits = self.hits(page);
        (hits.rects.len(), hits.current)
    }

    fn act(&mut self, action: PagedAction) {
        let request = request_of(action, self.doc).unwrap();
        assert!(self.k.run(request).unwrap()[0].result.is_ok());
    }
}

type Window = Harness<'static, Screen>;

/// Three pages with the texts "page 0", "page 1" and "page 2", and no find bar yet.
fn window() -> Window {
    window_of(|| FakePaged::word(3).open())
}

fn window_of(open: impl Fn() -> EngineDocument + Send + Sync + 'static) -> Window {
    let platform = FakePlatform::default();
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    platform.files.add("/a.docx", "a.docx", &file);
    // The engine decides what is in the file
    let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
    let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
    let engine = FakeEngine::default().with_capabilities(capabilities);
    let engine = engine.with_open(move |_, _| Ok(open()));
    // What an open needs, what shows a hit, and the feature under test
    let limits = limits_for(LimitsProfile::Desktop);
    let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
    let builder = builder.feature(DocumentsFeature::new(limits)).feature(InteractionFeature).feature(SettingsFeature);
    let builder = builder.feature(RecentsFeature).feature(ViewFeature).feature(NotificationsFeature);
    let builder = builder.feature(SelectionFeature).feature(SheetFeature::new(limits));
    let mut k = builder.feature(FindFeature::new(limits)).build().unwrap();
    k.run(CommandRequest::of::<OpenFile>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
    let doc = k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    // Where the pages are, or there is nothing to scroll
    let viewport =
        ViewportParams { doc, width: 800.0, height: 600.0, left: 0.0, top: 0.0, pixel_ratio: 1.0, scroll: 0 };
    k.run(CommandRequest::of::<Viewport>(viewport)).unwrap();
    // The bar uses the weights of the app
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    let mut window = Harness::builder()
        .with_size(vec2(900.0, 100.0))
        .with_context_setup(move |ctx| ctx.set_fonts(fonts))
        .build_ui_state(draw, Screen { k, doc });
    window.run_steps(2);
    window
}

/// One frame as the app draws it, and then the commands it asked for.
fn draw(ui: &mut eframe::egui::Ui, screen: &mut Screen) {
    let mut out = Intents::new();
    // Nothing while it is closed
    if let Some(vm) = screen.vm() {
        render_find_bar(ui, LOOK, &vm, false, &[], &mut out);
    }
    // After the frame, as the shell does it
    for request in out {
        assert!(screen.k.run(request).unwrap()[0].result.is_ok());
    }
}

/// Types, and lets the pause after the last key go by.
fn type_text(window: &mut Window, text: &str) {
    window.event(Event::Text(text.to_owned()));
    window.run_steps(2);
    // The clock of the test stands still by itself
    window.state_mut().k.advance(TYPING_PAUSE).unwrap();
    window.run_steps(2);
}

fn click(window: &mut Window, id: &'static str) {
    window.get(by().predicate(move |node| node.author_id() == Some(id))).click();
    window.run_steps(3);
}

fn count(window: &Window) -> String {
    let node = window.get(by().predicate(|node| node.author_id() == Some("search-count")));
    let node = node.accesskit_node();
    // A status has its text as its name
    node.label().or(node.value()).unwrap_or_default()
}

#[test]
fn typing_finds_marks_every_hit_and_the_keys_step_through_them() {
    let mut window = window();
    assert_eq!(window.state().vm(), None);
    window.state_mut().act(PagedAction::OpenSearch);
    window.run_steps(3);
    // The field has the focus at once
    type_text(&mut window, "page");
    assert_eq!(count(&window), "1 of 3");
    assert_eq!([0, 1, 2].map(|page| window.state().marks(page)), [(1, Some(0)), (1, None), (1, None)]);
    // The next one, on the next page
    window.key_press(Key::Enter);
    window.run_steps(3);
    assert_eq!((count(&window).as_str(), window.state().marks(1)), ("2 of 3", (1, Some(0))));
    let screen = window.state();
    assert_eq!(screen.k.kernel.read().document::<View>(screen.doc).unwrap().current, 1);
    // Back twice: past the first comes the last
    window.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    window.run_steps(2);
    window.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    window.run_steps(3);
    assert_eq!(count(&window), "3 of 3");
}

#[test]
fn match_case_asks_the_same_query_in_the_other_way() {
    let mut window = window();
    window.state_mut().act(PagedAction::OpenSearch);
    window.run_steps(3);
    type_text(&mut window, "PAGE");
    assert_eq!(count(&window), "1 of 3");
    // The text is in small letters
    click(&mut window, "search-match-case");
    window.state_mut().k.advance(TYPING_PAUSE).unwrap();
    window.run_steps(2);
    // The query stays as it was typed
    let vm = window.state().vm().unwrap();
    assert_eq!((vm.query.as_str(), vm.match_case, vm.total, vm.position), ("PAGE", true, 0, None));
    assert_eq!((count(&window).as_str(), window.state().marks(0)), ("No results", (0, None)));
}

#[test]
fn the_buttons_step_and_the_cross_leaves_nothing_behind() {
    let mut window = window();
    window.state_mut().act(PagedAction::OpenSearch);
    window.run_steps(3);
    type_text(&mut window, "page");
    // Forward and back again
    click(&mut window, "search-next");
    assert_eq!(count(&window), "2 of 3");
    click(&mut window, "search-previous");
    assert_eq!(count(&window), "1 of 3");
    click(&mut window, "search-close");
    assert_eq!((window.state().vm(), window.state().hits(0)), (None, PageHits::default()));
    // Opened again it is empty
    window.state_mut().act(PagedAction::OpenSearch);
    assert_eq!(window.state().vm().unwrap().query, "");
}

#[test]
fn the_keys_of_the_screen_work_without_the_field() {
    let mut window = window();
    window.state_mut().act(PagedAction::OpenSearch);
    window.run_steps(3);
    type_text(&mut window, "page");
    // Ctrl+Enter and Ctrl+Shift+Enter
    let position = |window: &Window| window.state().vm().unwrap().position;
    window.state_mut().act(PagedAction::SearchNext);
    assert_eq!(position(&window), Some(1));
    window.state_mut().act(PagedAction::SearchPrevious);
    assert_eq!(position(&window), Some(0));
    // Escape
    window.state_mut().act(PagedAction::CloseSearch);
    assert_eq!(window.state().vm(), None);
    // What is not about the search is somebody else's
    assert!(request_of(PagedAction::ZoomIn, window.state().doc).is_none());
}

#[test]
fn a_workbook_marks_cells_and_the_bar_names_the_sheet() {
    let sheets: [(&str, SheetVisibility, &[&[&str]]); 2] = [
        ("Sales", SheetVisibility::Visible, &[&["figures", ""], &["", "more figures"]]),
        ("Notes", SheetVisibility::Visible, &[&["old", "figures"]]),
    ];
    let mut window = window_of(move || FakeSheet::scripted(&sheets).open());
    window.state_mut().act(PagedAction::OpenSearch);
    window.run_steps(3);
    type_text(&mut window, "figures");
    let hits = |window: &Window| cell_hits(&window.state().k.kernel.read(), window.state().doc);
    // Every hit of the sheet, and the one the reader is at
    assert_eq!(count(&window), "1 of 3 in Sales");
    assert_eq!(hits(&window).cells_on(0), &BTreeSet::from([(0, 0), (1, 1)]));
    assert_eq!((hits(&window).current_on(0), hits(&window).current_on(1)), (Some((0, 0)), None));
    // The last one is on the other sheet
    window.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    window.run_steps(3);
    assert_eq!(count(&window), "3 of 3 in Notes");
    assert_eq!((hits(&window).current_on(0), hits(&window).current_on(1)), (None, Some((0, 1))));
    // A closed bar leaves no marks
    window.state_mut().act(PagedAction::CloseSearch);
    assert!(hits(&window).cells_on(0).is_empty() && hits(&window).current_on(1).is_none());
}
