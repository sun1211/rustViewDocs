//! PDF, VectorCraft and Figma documents in the whole app: the same screen of pages for each, with the real engine process
//! and without a window.
// Ported: $SRC packages/ui-dom/test/pdf.test.tsx (6 cases), vector.test.tsx (5 cases), design.test.tsx (5 cases)
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::accesskit::Rect;
use eframe::egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use vd_contracts::{DocumentKind, PaperTheme};

use vd_platform::fake::FakePlatform;
use vd_platform::native::{ENGINE_HOST_ARG, PackFontProvider, ProcessEngineHost};
use vd_platform::{FontProvider, Platform};
use vd_test_support::corpus::manifest;
use vd_ui_kit::icons::{IconName, kind_icon};
use vd_ui_kit::widgets::translate;
use vd_viewer_model::format::format_kind_label;
use vd_viewer_model::more_items::{MAX_MORE_ITEMS, MoreAction, MoreContext, build_more_items};
use vd_viewer_model::view_settings::DEFAULT_VIEW_SETTINGS;
use viewdocs::{App, build};

const DEADLINE: Duration = Duration::from_secs(30);

/// The app in front of its fake system.
struct Window {
    app: Harness<'static, App>,
    fake: FakePlatform,
}

impl Window {
    /// The app with one file, which it opens by itself; without a name the home screen.
    fn with(name: Option<&str>) -> Self {
        let fake = FakePlatform::default();
        // The real file, known by the name it has in the v1.0 tests
        if let Some(name) = name {
            let file = manifest().unwrap().into_iter().find(|file| file.original_name == name).unwrap();
            fake.files.add(&format!("/{name}"), name, &file.bytes().unwrap());
        }
        // As the native platform finds them
        let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        for font in PackFontProvider::for_this_os(pack).bundled_fonts().unwrap() {
            fake.fonts.add_bundled(font);
        }
        // The program itself is the engine process
        let program = PathBuf::from(env!("CARGO_BIN_EXE_viewdocs"));
        let host = ProcessEngineHost::new(program, vec![ENGINE_HOST_ARG.into()]);
        let platform = Platform { engine_host: Arc::new(host), ..fake.platform() };
        let files = name.map(|name| format!("/{name}")).into_iter().collect();
        let app = Harness::builder()
            .with_size(vec2(1280.0, 860.0))
            .with_step_dt(0.02)
            .build_eframe(|cc| build(&cc.egui_ctx, platform, files, false).unwrap());
        Self { app, fake }
    }

    /// The file is open and its first page is drawn.
    fn opened(name: &str) -> Self {
        let mut window = Self::with(Some(name));
        window.wait("page-canvas", |window| window.count("page-canvas") > 0);
        window
    }

    fn count(&self, id: &str) -> usize {
        self.app.query_all(by().predicate(|node| node.author_id() == Some(id))).count()
    }

    /// Names and values of everything on the screen, or in the place of one element.
    fn text(&self, within: Option<&str>) -> String {
        let place = within.map(|id| {
            let node = self.app.get(by().predicate(move |node| node.author_id() == Some(id)));
            node.accesskit_node().bounding_box().unwrap()
        });
        // Everything first, then what lies in the place
        let nodes = self.app.query_all(by().predicate(|_| true));
        // A drawn group does not list its parts, so they are found by their middle
        let inside = nodes.filter(|node| {
            let part = node.accesskit_node().bounding_box();
            let is_in = |place: Rect| {
                part.is_some_and(|part| {
                    let (x, y) = ((part.x0 + part.x1) / 2.0, (part.y0 + part.y1) / 2.0);
                    (place.x0..=place.x1).contains(&x) && (place.y0..=place.y1).contains(&y)
                })
            };
            place.is_none_or(is_in)
        });
        // A label has its text as the value
        let texts = inside.flat_map(|node| {
            let node = node.accesskit_node();
            [node.label(), node.value()]
        });
        texts.flatten().map(|text| text + "\n").collect()
    }

    /// Draws frames until something is so.
    fn wait(&mut self, what: &str, is_so: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !is_so(self) {
            assert!(start.elapsed() < DEADLINE, "{what} never came: {}", self.text(None));
            self.app.step();
            // Timers of the app, such as the pause after the last key
            self.fake.clock.advance(Duration::from_millis(20));
            // The engine is another process and needs its time
            std::thread::yield_now();
        }
    }

    fn click(&mut self, id: &str) {
        self.app.get(by().predicate(|node| node.author_id() == Some(id))).click();
        self.app.run_steps(2);
    }

    fn press(&mut self, key: Key, modifiers: Modifiers) {
        self.app.key_press_modifiers(modifiers, key);
        self.app.run_steps(2);
    }

    fn type_text(&mut self, text: &str) {
        self.app.event(Event::Text(text.to_owned()));
        self.app.run_steps(2);
    }
}

/// Bars, pages and sidebar of a document that was just opened.
fn check_screen(name: &str, pages: usize) {
    let window = Window::opened(name);
    let chip = window.text(Some("file-chip"));
    assert!(chip.contains(name) && chip.contains("View only"), "{chip}");
    // The pager and the status bar describe page 1
    assert_eq!(window.text(Some("pager-input")).lines().last(), Some("1"));
    assert!(window.text(Some("status-left")).contains(&format!("Page 1 of {pages}")));
    assert!(window.text(Some("pager-total")).contains(&format!("/ {pages}")));
    // One picture for each page beside the pages
    assert!(window.count("page-frame") > 0);
    assert_eq!(window.count("thumbnail"), pages);
}

/// Ctrl+F, a word that is there once, and Escape.
fn check_search(name: &str, word: &str) {
    let mut window = Window::opened(name);
    window.press(Key::F, Modifiers::COMMAND);
    window.wait("the search bar", |window| window.count("search-bar") > 0);
    // The bar has the focus when it opens
    window.type_text(word);
    window.wait("the count", |window| window.text(Some("search-count")).contains("1 of 1"));
    // Its field still has the focus
    window.press(Key::Escape, Modifiers::NONE);
    window.wait("the end of the search", |window| window.count("search-bar") == 0);
}

/// The dialog behind the name in the bar.
fn check_properties(name: &str, pages: usize, title: &str) {
    let mut window = Window::opened(name);
    window.click("file-chip");
    window.wait("the dialog", |window| window.count("info-modal") > 0);
    let text = window.text(Some("info-modal"));
    // Counted in pages, not in slides or sheets
    assert!(text.contains(&format!("Pages\n{pages}\n")) && text.contains(title), "{text}");
    assert!(text.contains("Document properties"), "{text}");
}

fn check_kind(kind: DocumentKind, label: &str, icon: IconName) {
    assert_eq!(format_kind_label(kind, &translate), label);
    assert_eq!(kind_icon(kind), icon);
    // The plain file is Word
    assert_eq!(kind_icon(DocumentKind::Word), IconName::File);
    let mut window = Window::with(None);
    window.wait("the home screen", |window| window.count("empty-state") > 0);
    // Nothing else is on the screen
    let home = window.text(None);
    assert!(home.contains(label), "{home}");
}

fn check_more(kind: DocumentKind) {
    let context = MoreContext {
        kind,
        view: &DEFAULT_VIEW_SETTINGS,
        capabilities: None,
        notes_open: false,
        embedded: false,
        can_reopen_as_text: false,
    };
    let items = build_more_items(&context, &translate);
    // No markup and no field codes: there are none
    let ids: Vec<_> = items.iter().map(|item| item.id).collect();
    assert_eq!(ids, ["layout", "paper", "status", "theme", "properties", "shortcuts"]);
    assert!(items.len() <= MAX_MORE_ITEMS);
    // From white to dark
    assert_eq!(items[1].action, MoreAction::Paper(PaperTheme::Dark));
}

#[test]
fn a_pdf_is_shown_in_the_paged_viewer_with_its_pager_page_frames_sidebar_and_status_bar() {
    check_screen("Field manual.pdf", 5);
}

#[test]
fn text_in_a_pdf_is_found_through_the_search_bar() {
    check_search("Field manual.pdf", "Reference");
}

#[test]
fn the_password_of_a_pdf_is_asked_for_a_wrong_one_rejected_and_the_right_one_opens_it() {
    let mut window = Window::with(Some("Secret.pdf"));
    window.wait("the question", |window| window.count("password-modal") > 0);
    window.type_text("wrong");
    window.click("password-open");
    window.wait("the message", |window| window.count("password-wrong") > 0);
    // Typed without a click: the new question has the focus, and its field is empty
    window.type_text("ViewDocs1");
    window.press(Key::Enter, Modifiers::NONE);
    window.wait("the document", |window| window.count("file-chip") > 0);
    assert_eq!(window.count("password-modal"), 0);
    // Neither the password nor the name
    let log = format!("{:?}", window.fake.log.lines());
    assert!(!log.contains("ViewDocs1") && !log.contains("Secret"), "{log}");
}

#[test]
fn the_properties_of_a_pdf_open_from_the_file_chip_with_the_page_count() {
    check_properties("Field manual.pdf", 5, "Field manual");
}

#[test]
fn the_pdf_kind_has_its_label_its_icon_and_its_place_on_the_home_screen() {
    check_kind(DocumentKind::Pdf, "PDF", IconName::Pdf);
}

#[test]
fn the_more_menu_of_a_pdf_offers_only_layout_paper_and_the_shared_items() {
    check_more(DocumentKind::Pdf);
}

#[test]
fn a_vector_document_is_shown_in_the_paged_viewer_with_its_pager_page_frames_sidebar_and_status_bar() {
    check_screen("Field poster.vectorcraft", 3);
}

#[test]
fn text_in_a_vector_document_is_found_through_the_search_bar() {
    check_search("Field poster.vectorcraft", "Reference");
}

#[test]
fn the_properties_of_a_vector_document_open_from_the_file_chip_with_the_page_count() {
    check_properties("Field poster.vectorcraft", 3, "Field poster");
}

#[test]
fn the_vector_kind_has_its_label_its_icon_and_its_place_on_the_home_screen() {
    check_kind(DocumentKind::Vector, "VectorCraft", IconName::Vector);
}

#[test]
fn the_more_menu_of_a_vector_document_offers_only_layout_paper_and_the_shared_items() {
    check_more(DocumentKind::Vector);
}

#[test]
fn a_design_document_is_shown_in_the_paged_viewer_with_its_pager_page_frames_sidebar_and_status_bar() {
    check_screen("Trail app.figcraft", 3);
}

#[test]
fn text_in_a_design_document_is_found_through_the_search_bar() {
    check_search("Trail app.figcraft", "Reference");
}

#[test]
fn the_properties_of_a_design_document_open_from_the_file_chip_with_the_page_count() {
    check_properties("Trail app.figcraft", 3, "Trail app");
}

#[test]
fn the_design_kind_has_its_label_its_icon_and_its_place_on_the_home_screen() {
    check_kind(DocumentKind::Design, "Figma", IconName::Design);
}

#[test]
fn the_more_menu_of_a_design_document_offers_only_layout_paper_and_the_shared_items() {
    check_more(DocumentKind::Design);
}
