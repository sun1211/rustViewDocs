//! The outline in the sidebar: its rows, the filter, and what a click answers.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::sync::Arc;

use eframe::egui::{Event, Ui, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use vd_contracts::{DocId, EngineCapabilities, EngineDocument, KindCapabilities, OpenDocuments};
use vd_feature_documents::{DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::InteractionFeature;
use vd_feature_outline::OutlineFeature;
use vd_feature_outline::ui::{OutlineState, OutlineUi, OutlineVm, outline_vm, render_outline_panel};
use vd_feature_recents::RecentsFeature;
use vd_feature_settings::SettingsFeature;
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{FakePaged, FakeSlides};
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::Look;

const LOOK: Look = Look { theme: AppTheme::Light, reduced_motion: false };

/// The panel over an open document.
struct Panel {
    k: TestKernel,
    doc: DocId,
    ui: OutlineUi,
    current: u32,
    chosen: Option<u32>,
}

impl Panel {
    fn vm(&mut self) -> OutlineVm {
        outline_vm(&self.k.kernel.read(), &mut self.ui, self.doc, self.current)
    }
}

type Window = Harness<'static, Panel>;

/// "Page 1" with "Home" (page 0) and "Detail" (page 1) below it.
fn design() -> EngineDocument {
    FakePaged::design(2).open()
}

fn window(open: fn() -> EngineDocument) -> Window {
    let platform = FakePlatform::default();
    // The engine decides what is in the file
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    platform.files.add("/a.docx", "a.docx", &file);
    let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
    let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
    let engine = FakeEngine::default().with_capabilities(capabilities).with_open(move |_, _| Ok(open()));
    // What an open needs, and the feature under test
    let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
    let builder = builder.feature(DocumentsFeature::new(limits_for(LimitsProfile::Desktop)));
    let builder = builder.feature(InteractionFeature).feature(SettingsFeature).feature(RecentsFeature);
    let mut k = builder.feature(OutlineFeature).build().unwrap();
    k.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
    let doc = k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    let panel = Panel { k, doc, ui: OutlineUi::default(), current: 0, chosen: None };
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    // A sidebar without a window
    let mut window = Harness::builder()
        .with_size(vec2(240.0, 400.0))
        .with_context_setup(move |ctx| ctx.set_fonts(fonts))
        .build_ui_state(draw, panel);
    window.run_steps(3);
    window
}

fn draw(ui: &mut Ui, panel: &mut Panel) {
    let vm = panel.vm();
    // Kept, because the click lasts one frame
    panel.chosen = render_outline_panel(ui, LOOK, &vm, &mut panel.ui).or(panel.chosen);
}

fn labels(window: &Window, id: &'static str) -> Vec<String> {
    let nodes = window.query_all(by().predicate(move |node| node.author_id() == Some(id)));
    nodes.map(|node| node.accesskit_node().label().or(node.accesskit_node().value()).unwrap_or_default()).collect()
}

fn click(window: &mut Window, id: &'static str, nth: usize) {
    window.query_all(by().predicate(move |node| node.author_id() == Some(id))).nth(nth).unwrap().click();
    window.run_steps(3);
}

/// Types into the filter.
fn filter(window: &mut Window, text: &str) {
    click(window, "outline-filter", 0);
    window.event(Event::Text(text.to_owned()));
    window.run_steps(3);
}

#[test]
fn a_heading_answers_its_page_and_its_chevron_only_closes_it() {
    let mut window = window(design);
    assert_eq!(labels(&window, "outline-row"), ["Page 1", "Home", "Detail"]);
    // The chevron does not choose the heading
    click(&mut window, "outline-toggle", 0);
    assert_eq!((labels(&window, "outline-row"), window.state().chosen), (vec!["Page 1".to_owned()], None));
    click(&mut window, "outline-toggle", 0);
    assert_eq!(labels(&window, "outline-row").len(), 3);
    // The page of the heading, not its place in the list
    click(&mut window, "outline-row", 2);
    assert_eq!(window.state().chosen, Some(1));
}

#[test]
fn the_marked_heading_follows_the_page() {
    let mut window = window(design);
    // The last heading that begins at or before the page being read
    assert_eq!(window.state_mut().vm().active.as_deref(), Some("0.0"));
    window.state_mut().current = 1;
    assert_eq!(window.state_mut().vm().active.as_deref(), Some("0.1"));
    // Closed, the heading above stands for it
    click(&mut window, "outline-toggle", 0);
    assert_eq!(window.state_mut().vm().active.as_deref(), Some("0"));
}

#[test]
fn the_filter_finds_headings_below_a_closed_one_and_says_when_there_are_none() {
    let mut window = window(design);
    click(&mut window, "outline-toggle", 0);
    filter(&mut window, "detail");
    // With the heading above it, so the user sees where it stands
    assert_eq!(labels(&window, "outline-row"), ["Page 1", "Detail"]);
    filter(&mut window, "zzzz");
    assert!(labels(&window, "outline-row").is_empty());
    assert_eq!(labels(&window, "outline-filter-none"), ["No headings match."]);
    // The field is still there to change it
    assert_eq!(labels(&window, "outline-filter").len(), 1);
}

// Ported: $SRC packages/ui-dom/test/search-app.test.tsx "[F-SEARCH-23] filters the outline to the matching headings and their parents, forgiving typos, and says when none match"
#[test]
fn the_filter_forgives_a_typo_and_gives_the_outline_back() {
    let mut window = window(design);
    // Two letters changed places
    filter(&mut window, "detial");
    assert_eq!(labels(&window, "outline-row"), ["Page 1", "Detail"]);
    // Empty again: everything
    window.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::A);
    window.key_press(eframe::egui::Key::Backspace);
    window.run_steps(3);
    assert_eq!(labels(&window, "outline-row"), ["Page 1", "Home", "Detail"]);
}

#[test]
fn a_document_without_headings_says_so_and_has_no_filter() {
    let mut window = window(|| FakeSlides::new(0, &[], &[]).open());
    assert_eq!(labels(&window, "outline-empty"), ["This document has no headings."]);
    assert!(labels(&window, "outline-filter").is_empty());
    // An outline that is not there yet is not an empty one
    window.state_mut().doc = DocId(99);
    assert_eq!(window.state_mut().vm().state, OutlineState::Rows);
}

#[test]
fn another_document_starts_with_every_heading_and_no_filter() {
    let mut window = window(design);
    click(&mut window, "outline-toggle", 0);
    filter(&mut window, "home");
    // Its places say nothing about the headings of another one
    let first = window.state().doc;
    window.state_mut().doc = DocId(99);
    assert_eq!(window.state_mut().vm().filter, "");
    // Back again it is afresh as well, as in v1.0
    window.state_mut().doc = first;
    assert_eq!(window.state_mut().vm().rows.len(), 3);
}
