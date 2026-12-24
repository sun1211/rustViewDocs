//! The palette with the real kernel: its list, the keys, what a chosen row does, and other spellings in the find bar.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use eframe::egui::{Event, Key, Modifiers, Ui, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use vd_contracts::{DocId, EngineCapabilities, FindHit, KindCapabilities, OpenDocuments, SheetVisibility, SlideInfo};
use vd_feature_documents::{DocumentsFeature, Open as OpenFile, OpenParams};
use vd_feature_find::ui::{find_vm, missing_word, render_find_bar};
use vd_feature_find::{Find, FindFeature, Open as OpenFind};
use vd_feature_interaction::{Dialogs, InteractionFeature, Panel, ShowPanel};
use vd_feature_notifications::NotificationsFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_search::ui::{PaletteUi, other_spellings, palette_vm, render_palette_panel};
use vd_feature_search::{Search, SearchFeature, TYPING_PAUSE};
use vd_feature_selection::SelectionFeature;
use vd_feature_settings::SettingsFeature;
use vd_feature_sheet::SheetFeature;
use vd_feature_view::ViewFeature;
use vd_formats::{LimitsProfile, limits_for, search_limits_for};
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{FakePaged, FakeSheet, FakeSlides};
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};
use vd_ui_kit::Intents;
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::Look;
use vd_viewer_model::keys::Command;
use vd_viewer_model::palette::PaletteMode;

const LOOK: Look = Look { theme: AppTheme::Light, reduced_motion: false };

struct App {
    k: TestKernel,
    palette: PaletteUi,
    /// Commands that were left for the window, and how many frames were drawn without the palette before each.
    commands: Vec<(Command, usize)>,
    frames_without: usize,
    /// While set, what the frames ask for waits here: a kernel that is busy.
    held: Option<Intents>,
}

type Window = Harness<'static, App>;

impl App {
    fn active(&self) -> Option<DocId> {
        self.k.kernel.read().slice::<OpenDocuments>().unwrap().active
    }

    /// The name of the document in front.
    fn front(&self) -> String {
        let view = self.k.kernel.read();
        let documents = view.slice::<OpenDocuments>().unwrap();
        documents.get(documents.active.unwrap()).unwrap().name.clone()
    }

    fn panel(&self) -> Option<Panel> {
        self.k.kernel.read().slice::<Dialogs>().unwrap().panel
    }

    fn find(&self) -> Find {
        self.k.kernel.read().document::<Find>(self.active().unwrap()).unwrap().clone()
    }

    fn show(&mut self, panel: Panel) {
        self.k.run(CommandRequest::of::<ShowPanel>(Some(panel))).unwrap();
    }
}

/// A window with these files open: a lease of two pages, a budget and a deck, all with an invoice.
fn window(files: &[&str]) -> Window {
    let platform = FakePlatform::default();
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    // One valid package; the engine decides by the name what is in it
    for name in ["lease.docx", "budget.docx", "deck.docx"] {
        platform.files.add(&format!("/{name}"), name, &file);
    }
    let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
    let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
    let engine = FakeEngine::default().with_capabilities(capabilities).with_open(|request, _| {
        // The same word stands in all three
        let rows: [&[&str]; 2] = [&["Invoice", "12,480"], &["Travel", "950"]];
        let slide = SlideInfo { title: Some("Plan".into()), ..SlideInfo::default() };
        let lease = [vec!["Lease agreement"], vec!["The invoice is due monthly", "Late fee applies"]];
        Ok(match request.name.as_str() {
            "budget.docx" => FakeSheet::scripted(&[("Totals", SheetVisibility::Visible, &rows)]).open(),
            "deck.docx" => FakeSlides::scripted(vec![(slide, vec!["Plan".into(), "Invoice review".into()])]).open(),
            _ => FakePaged::scripted_word(lease.map(|page| page.into_iter().map(str::to_owned).collect()).to_vec())
                .open(),
        })
    });
    let limits = limits_for(LimitsProfile::Desktop);
    let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
    // What an open needs, what shows a hit, and the feature under test
    let builder = builder.feature(DocumentsFeature::new(limits)).feature(InteractionFeature).feature(SettingsFeature);
    let builder = builder.feature(RecentsFeature).feature(ViewFeature).feature(NotificationsFeature);
    let builder = builder.feature(SelectionFeature).feature(SheetFeature::new(limits));
    let builder = builder.feature(FindFeature::new(limits));
    let mut k =
        builder.feature(SearchFeature::new(search_limits_for(LimitsProfile::Desktop), &limits)).build().unwrap();
    // The last one is in front
    for file in files {
        k.run(CommandRequest::of::<OpenFile>(OpenParams { paths: vec![format!("/{file}")] })).unwrap();
    }
    // The panel uses the weights of the app
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    let app = App { k, palette: PaletteUi::default(), commands: Vec::new(), frames_without: 0, held: None };
    let mut window = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .with_context_setup(move |ctx| ctx.set_fonts(fonts))
        .build_ui_state(draw, app);
    window.run_steps(2);
    window
}

/// One frame as the app draws it, and then the commands it asked for.
fn draw(ui: &mut Ui, app: &mut App) {
    let (view, mut out) = (app.k.kernel.read(), Intents::new());
    // The find bar of the document in front
    if let Some(bar) = app.active().and_then(|doc| find_vm(&view, doc)) {
        let words = other_spellings(&view, bar.doc, missing_word(&view, bar.doc), &mut out);
        render_find_bar(ui, LOOK, &bar, false, &words, &mut out);
    }
    // The window knows which palette is open
    let mode = match app.panel() {
        Some(Panel::Palette) => Some(PaletteMode::All),
        Some(Panel::PaletteContent) => Some(PaletteMode::Content),
        _ => None,
    };
    let chosen = app.palette.follow(mode, &mut out);
    app.commands.extend(chosen.map(|command| (command, app.frames_without)));
    app.frames_without = if mode.is_none() { app.frames_without + 1 } else { 0 };
    if let Some(vm) = palette_vm(&view, &app.palette) {
        render_palette_panel(ui.ctx(), LOOK, &vm, &mut app.palette, &mut out);
    }
    if let Some(held) = &mut app.held {
        held.append(&mut out);
    }
    // After the frame, as the shell does it
    for request in out {
        let outcomes = app.k.run(request).unwrap();
        assert!(outcomes[0].result.is_ok(), "{}: {:?}", outcomes[0].id, outcomes[0].result);
    }
}

/// Opens a palette and lets it be drawn.
fn open(files: &[&str], panel: Panel) -> Window {
    // As its key does it
    let mut window = window(files);
    window.state_mut().show(panel);
    window.run_steps(3);
    window
}

fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run_steps(4);
}

/// Replaces the text of the field that has the focus, and lets the pause after the last key go by.
fn type_over(window: &mut Window, text: &str) {
    press(window, Modifiers::COMMAND, Key::A);
    window.event(Event::Text(text.to_owned()));
    window.run_steps(2);
    // The clock of the test stands still by itself
    window.state_mut().k.advance(TYPING_PAUSE).unwrap();
    window.run_steps(3);
}

fn count(window: &Window, id: &'static str) -> usize {
    window.query_all(by().predicate(move |node| node.author_id() == Some(id))).count()
}

/// Name and description of each element, in order.
fn texts(window: &Window, id: &'static str) -> Vec<(String, String)> {
    let nodes = window.query_all(by().predicate(move |node| node.author_id() == Some(id)));
    let text = |node: &egui_kittest::kittest::AccessKitNode<'_>| {
        // Texts have a value, controls a label
        let name = node.label().or(node.value()).unwrap_or_default();
        (name, node.description().unwrap_or_default())
    };
    nodes.map(|node| text(&node.accesskit_node())).collect()
}

fn names(window: &Window) -> Vec<String> {
    texts(window, "palette-row").into_iter().map(|(name, _)| name).collect()
}

/// The highlighted rows by their place in the list.
fn highlighted(window: &Window) -> Vec<usize> {
    let rows = window.query_all(by().predicate(|node| node.author_id() == Some("palette-row")));
    let rows = rows.enumerate().filter(|(_, row)| row.accesskit_node().is_selected() == Some(true));
    rows.map(|(place, _)| place).collect()
}

// Ported: $SRC packages/ui-dom/test/search-app.test.tsx "[F-SEARCH-19] Ctrl+K opens the palette on the home screen, filters commands as you type, runs one with Enter and closes with Escape"
#[test]
fn at_home_there_are_commands_enter_runs_one_and_two_keys_close() {
    let mut window = open(&[], Panel::Palette);
    // No document: no group for them, and no command that needs one
    let groups = ["palette-group-commands", "palette-group-documents", "palette-group-recent", "palette-group-content"];
    assert_eq!(groups.map(|group| count(&window, group)), [1, 0, 0, 0]);
    let commands = names(&window);
    assert!(commands.iter().any(|name| name == "Open a file"), "{commands:?}");
    assert!(!commands.iter().any(|name| name == "Close this tab"), "{commands:?}");
    // Typing narrows the list; Enter puts the shortcuts in the place of the palette
    type_over(&mut window, "keyboard");
    assert_eq!(names(&window), ["Keyboard shortcuts"]);
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!((window.state().panel(), count(&window, "palette")), (Some(Panel::Shortcuts), 0));
    // Its own shortcut and Escape close it, and nothing typed is kept
    for (modifiers, key) in [(Modifiers::COMMAND, Key::K), (Modifiers::NONE, Key::Escape)] {
        window.state_mut().show(Panel::Palette);
        window.run_steps(3);
        assert_eq!(names(&window), commands);
        press(&mut window, modifiers, key);
        assert_eq!((window.state().panel(), count(&window, "palette")), (None, 0));
    }
    assert!(window.state().commands.is_empty());
}

#[test]
fn a_command_is_left_for_the_window_once_the_palette_is_gone() {
    let mut window = open(&["lease.docx"], Panel::Palette);
    type_over(&mut window, "zoom in");
    assert_eq!(names(&window)[0], "Zoom in");
    press(&mut window, Modifiers::NONE, Key::Enter);
    // After one frame without the palette, so the file picker does not stand over it; and only once
    assert_eq!(window.state().commands, [(Command::ZoomIn, 1)]);
    // While the palette is still there, however long that takes, the command waits
    window.state_mut().show(Panel::Palette);
    window.run_steps(3);
    type_over(&mut window, "zoom out");
    window.state_mut().held = Some(Intents::new());
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!((count(&window, "palette"), window.state().commands.len()), (1, 1));
    // Now it closes
    let held = window.state_mut().held.take().unwrap();
    held.into_iter().for_each(|request| drop(window.state_mut().k.run(request).unwrap()));
    window.run_steps(3);
    assert_eq!(window.state().commands[1..], [(Command::ZoomOut, 1)]);
}

// Ported: $SRC packages/ui-dom/test/search-app.test.tsx "[F-SEARCH-19] moves with the arrows, switches to an open document by name, and shows a no-results note"
#[test]
fn the_arrows_go_round_and_a_name_shows_its_document() {
    let mut window = open(&["lease.docx", "budget.docx"], Panel::Palette);
    // The one that is shown comes first
    let names = names(&window);
    let place = |name: &str| names.iter().position(|row| row == name).unwrap();
    assert_eq!((count(&window, "palette-group-documents"), place("budget.docx") + 1), (1, place("lease.docx")));
    // Down, up, and up again from the first to the last
    assert_eq!(highlighted(&window), [0]);
    press(&mut window, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(highlighted(&window), [1]);
    press(&mut window, Modifiers::NONE, Key::ArrowUp);
    press(&mut window, Modifiers::NONE, Key::ArrowUp);
    assert_eq!(highlighted(&window), [names.len() - 1]);
    // Another text begins at the first row again
    type_over(&mut window, "lease.docx");
    assert_eq!(highlighted(&window), [0]);
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!((window.state().front(), window.state().panel()), ("lease.docx".to_owned(), None));
    // Said only after the search has ended
    window.state_mut().show(Panel::Palette);
    window.run_steps(3);
    type_over(&mut window, "qqqqzzzz");
    assert_eq!((count(&window, "palette-row"), count(&window, "palette-none")), (0, 1));
}

// Ported: $SRC packages/ui-dom/test/search-app.test.tsx "[F-SEARCH-20] Ctrl+Shift+F searches the text of every open document, ranked, with excerpts and badges"
#[test]
fn the_text_of_every_document_is_searched() {
    let mut window = open(&["lease.docx", "budget.docx", "deck.docx"], Panel::PaletteContent);
    let field = window.get(by().predicate(|node| node.author_id() == Some("palette-input")));
    let hint = field.accesskit_node().placeholder().unwrap_or_default().to_owned();
    assert_eq!((hint.as_str(), count(&window, "palette-empty")), ("Search the text of all open documents", 1));
    // Place, excerpt and what found it
    type_over(&mut window, "invoice");
    let mut rows = texts(&window, "palette-row");
    rows.sort();
    let row = |name: &str, about: &str| (name.to_owned(), format!("{about}, Found by: Exact, Words"));
    assert_eq!(
        rows,
        [
            row("budget.docx", "Totals, A1, Invoice | 12,480"),
            row("deck.docx", "Slide 1, Plan Invoice review"),
            row("lease.docx", "Page 2, The invoice is due monthly Late fee applies"),
        ]
    );
    // A typo
    type_over(&mut window, "invoise");
    let rows = texts(&window, "palette-row");
    assert!(rows.len() == 3 && rows.iter().all(|(_, about)| about.ends_with("Found by: Similar")), "{rows:?}");
    // One kind only, and a filter that does not exist
    type_over(&mut window, "invoice kind:xlsx");
    assert_eq!(names(&window), ["budget.docx"]);
    type_over(&mut window, "invoice kind:nonsense");
    let status = texts(&window, "palette-status");
    assert!(status[0].0.contains("kind:nonsense"), "{status:?}");
}

// Ported: $SRC packages/ui-dom/test/search-app.test.tsx "[F-SEARCH-21] choosing a text hit opens that document at the hit with the find bar on the matched word"
#[test]
fn a_hit_shows_its_document_with_the_find_bar_on_the_word() {
    let mut window = open(&["lease.docx", "budget.docx"], Panel::PaletteContent);
    // The lease is behind the budget
    type_over(&mut window, "late fee");
    assert_eq!(names(&window)[0], "lease.docx");
    press(&mut window, Modifiers::NONE, Key::Enter);
    window.state_mut().k.advance(vd_feature_find::TYPING_PAUSE).unwrap();
    window.run_steps(3);
    assert_eq!((window.state().front(), window.state().panel()), ("lease.docx".to_owned(), None));
    // Its second page
    let find = window.state().find();
    assert!(find.is_open && matches!(find.current(), Some(FindHit::Paged { index: 1, .. })), "{:?}", find.current());
    assert_eq!((find.query.as_str(), texts(&window, "search-count")[0].0.as_str()), ("Late", "1 of 1"));
    // A cell, now that the budget is behind the lease
    window.state_mut().show(Panel::PaletteContent);
    window.run_steps(3);
    type_over(&mut window, "12,480");
    press(&mut window, Modifiers::NONE, Key::Enter);
    window.state_mut().k.advance(vd_feature_find::TYPING_PAUSE).unwrap();
    window.run_steps(3);
    let find = window.state().find();
    assert_eq!((window.state().front().as_str(), find.query.as_str()), ("budget.docx", "12"));
    assert!(matches!(find.current(), Some(FindHit::Cell { row: 0, col: 1, .. })), "{:?}", find.current());
}

#[test]
fn a_closed_palette_asks_nothing_and_forgets_its_answer() {
    let mut window = open(&["lease.docx"], Panel::PaletteContent);
    type_over(&mut window, "invoice");
    let search = |window: &Window| window.state().k.kernel.read().slice::<Search>().unwrap().clone();
    assert!(search(&window).answer.is_some());
    // Whoever closes it, for example a question of the shell
    window.state_mut().k.run(CommandRequest::of::<ShowPanel>(None)).unwrap();
    window.run_steps(3);
    // Else the next one would begin with old hits
    let search = search(&window);
    assert!(search.answer.is_none() && search.asked.is_none());
}

// Ported: $SRC packages/ui-dom/test/search-app.test.tsx "[F-SEARCH-22] the find bar offers the document's own words when nothing was found, and clicking one runs it"
#[test]
fn the_find_bar_offers_the_words_of_the_document() {
    let mut window = window(&["lease.docx"]);
    let doc = window.state().active().unwrap();
    window.state_mut().k.run(CommandRequest::of::<OpenFind>(doc)).unwrap();
    window.run_steps(3);
    // Not in the document
    type_over(&mut window, "invoise");
    window.state_mut().k.advance(vd_feature_find::TYPING_PAUSE).unwrap();
    window.run_steps(4);
    assert_eq!(texts(&window, "search-count")[0].0, "No results");
    // The one word that is near
    let words: Vec<String> = texts(&window, "search-suggestion").into_iter().map(|(word, _)| word).collect();
    assert_eq!((words, count(&window, "search-suggestions")), (vec!["invoice".to_owned()], 1));
    // Another missing word does not get the offer of the one before
    let (view, mut out) = (window.state().k.kernel.read(), Intents::new());
    assert_eq!(missing_word(&view, doc), Some("invoise"));
    assert_eq!((other_spellings(&view, doc, Some("agrement"), &mut out), out.len()), (Vec::new(), 1));
    // A click searches for the word, and the offer goes
    window.get(by().predicate(|node| node.author_id() == Some("search-suggestion"))).click();
    window.run_steps(2);
    window.state_mut().k.advance(vd_feature_find::TYPING_PAUSE).unwrap();
    window.run_steps(4);
    assert_eq!(
        (texts(&window, "search-count")[0].0.as_str(), window.state().find().query.as_str()),
        ("1 of 1", "invoice")
    );
    assert_eq!(count(&window, "search-suggestions"), 0);
    // The document has this word, so none is asked for
    assert_eq!(missing_word(&window.state().k.kernel.read(), doc), None);
}
