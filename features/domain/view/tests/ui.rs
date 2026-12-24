//! The screen of pages with the real kernel: what it reports, and where it scrolls to.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{Key, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use vd_contracts::{EngineCapabilities, EngineDocument, KindCapabilities, PageLayoutMode, PaperTheme, ViewSettings};
use vd_feature_documents::{CloseAll, DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::{Dialogs, InteractionFeature, Panel};
use vd_feature_recents::RecentsFeature;
use vd_feature_render::RenderFeature;
use vd_feature_settings::SettingsFeature;
use vd_feature_view::ui::{
    ChromeVm, PagedScreenVm, PagedUi, ScreenEvent, answer, choose, chrome_vm, event_of_key, paged_screen_vm,
    render_document_screen, render_paged_screen,
};
use vd_feature_view::{GoTo, GoToParams, View, ViewFeature, Zoom, ZoomChange, ZoomParams};
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{FakePaged, FakeSlides};
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};
use vd_ui_kit::paged_list::PageNoun;
use vd_ui_kit::theme::{AppTheme, Breakpoint};
use vd_ui_kit::widgets::Look;
use vd_viewer_model::fit::FitMode;
use vd_viewer_model::keys::Command;
use vd_viewer_model::more_items::MoreAction;
use vd_viewer_model::screen_commands::PagedAction;

const LOOK: Look = Look { theme: AppTheme::Light, reduced_motion: false };

/// The kernel, and what the last frame drew and asked for.
struct Screen {
    k: TestKernel,
    /// The page, whether it has a whole picture, and its place on the screen.
    pages: Vec<(u32, usize, f32)>,
    asked: Vec<CommandRequest>,
}

type Window = Harness<'static, Screen>;

/// The app with one open file that the engine reads as `open` says.
fn kernel(open: impl Fn() -> EngineDocument + Send + Sync + 'static) -> TestKernel {
    let platform = FakePlatform::default();
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    platform.files.add("/a.docx", "a.docx", &file);
    // The kind is what the engine answers
    let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
    let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
    let engine = FakeEngine::default().with_capabilities(capabilities).with_open(move |_, _| Ok(open()));
    // The features an open needs, the one that draws, and the one under test
    let limits = limits_for(LimitsProfile::Desktop);
    let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
    let builder = builder.feature(DocumentsFeature::new(limits)).feature(InteractionFeature).feature(SettingsFeature);
    let builder = builder.feature(RecentsFeature).feature(RenderFeature::new(limits)).feature(ViewFeature);
    let mut k = builder.build().unwrap();
    k.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
    k
}

fn window(k: TestKernel) -> Window {
    Harness::builder().with_size(vec2(900.0, 700.0)).with_step_dt(0.02).build_ui_state(
        |ui, screen: &mut Screen| {
            // Every frame starts from the state
            screen.pages.clear();
            let Some(vm) = paged_screen_vm(&screen.k.kernel.read()) else { return };
            let pages = &mut screen.pages;
            // The pixels belong to another feature, so only places are kept
            render_paged_screen(
                ui,
                LOOK,
                &vm,
                &mut |_, slot| {
                    assert_eq!((slot.doc, slot.css_per_pt), (vm.doc, vm.css_per_pt));
                    // Only its own pictures
                    assert!(slot.pictures.iter().all(|item| item.index == slot.at.index));
                    pages.push((slot.at.index, slot.pictures.len(), slot.at.rect.top()));
                },
                &mut screen.asked,
            );
        },
        Screen { k, pages: Vec::new(), asked: Vec::new() },
    )
}

/// Frames as the shell runs them, until one asks for nothing; how many asked.
fn rest(window: &mut Window) -> usize {
    for round in 0..10 {
        window.step();
        let screen = window.state_mut();
        // What waits in the kernel first: a scroll that comes with a result counts as well
        let asked = std::mem::take(&mut screen.asked);
        if asked.is_empty() {
            return round;
        }
        // As the shell does it after the frame
        for request in asked {
            assert_eq!(request.id(), "view.viewport");
            assert!(screen.k.run(request).unwrap()[0].result.is_ok());
        }
    }
    panic!("the screen reports for ever");
}

fn vm(window: &Window) -> PagedScreenVm {
    paged_screen_vm(&window.state().k.kernel.read()).unwrap()
}

/// How the `view` feature sees the document.
fn state(window: &Window) -> View {
    window.state().k.kernel.read().document::<View>(vm(window).doc).unwrap().clone()
}

#[test]
fn the_first_frame_reports_the_viewport_and_the_pages_follow() {
    let mut window = window(kernel(|| FakePaged::word(9).open()));
    rest(&mut window);
    let view = state(&window);
    // The first page is on screen, and its picture was asked for
    assert_eq!((view.current, view.visible.map(|pages| pages.first)), (0, Some(0)));
    assert!(window.state().pages.iter().any(|(index, pictures, _)| (*index, *pictures) == (0, 1)));
    // Nothing changes any more, so nothing is reported any more
    for _ in 0..5 {
        window.step();
        assert!(window.state().asked.is_empty());
    }
}

#[test]
fn before_the_pages_are_known_no_viewport_is_reported() {
    // The sidebar comes with the pages, so the room of now is not the one they will have
    let mut window = window(kernel(|| FakePaged::word(0).open()));
    window.step();
    assert!(state(&window).sizes.is_empty());
    assert!(window.state().asked.is_empty());
}

#[test]
fn another_size_of_the_window_is_reported() {
    let mut window = window(kernel(|| FakePaged::word(9).open()));
    rest(&mut window);
    let before = vm(&window).layout.clone();
    window.set_size(vec2(500.0, 300.0));
    assert!(rest(&mut window) > 0);
    // Fit to the width: other sizes, other places
    assert_ne!(vm(&window).layout.pages, before.pages);
    // Pictures follow a zoom once it has stood still
    window.state_mut().k.advance(Duration::from_secs(1)).unwrap();
    rest(&mut window);
    // A screen with twice the pixels gets pictures with twice the pixels
    let scale = |window: &Window| state(window).pictures.first().unwrap().scale;
    let (zoom, before) = (state(&window).zoom, scale(&window));
    window.set_pixels_per_point(2.0);
    window.set_size(vec2(500.0, 300.0));
    assert!(rest(&mut window) > 0);
    window.state_mut().k.advance(Duration::from_secs(1)).unwrap();
    rest(&mut window);
    let grown = scale(&window) / before;
    assert!((grown - 2.0 * state(&window).zoom / zoom).abs() < 0.01, "{grown}");
}

#[test]
fn a_page_that_is_gone_to_comes_to_the_top_and_the_scroll_counts_once() {
    let mut window = window(kernel(|| FakePaged::word(9).open()));
    rest(&mut window);
    let doc = vm(&window).doc;
    let go = CommandRequest::of::<GoTo>(GoToParams { doc, page: 5, offset_pt: None, is_smooth: false });
    window.state_mut().k.run(go).unwrap();
    rest(&mut window);
    let top = |window: &Window| window.state().pages.iter().find(|(index, ..)| *index == 5).unwrap().2;
    // With the gap of 16 above it, in a test window that has a margin of 8
    assert!((top(&window) - 24.0).abs() < 1.0, "{}", top(&window));
    assert_eq!(state(&window).current, 5);
    // The user scrolls on: the old request does not pull the page back
    window.hover_at(eframe::egui::pos2(400.0, 300.0));
    window.event(eframe::egui::Event::MouseWheel {
        source: eframe::egui::MouseWheelSource::Wheel,
        unit: eframe::egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -120.0),
        phase: eframe::egui::TouchPhase::Move,
        modifiers: eframe::egui::Modifiers::NONE,
    });
    // The wheel glides for some frames
    window.run_steps(30);
    window.state_mut().asked.clear();
    window.step();
    rest(&mut window);
    assert!(top(&window) < -80.0, "{}", top(&window));
}

#[test]
fn a_zoom_keeps_the_place_and_the_scale_of_the_slot_follows() {
    let mut window = window(kernel(|| FakePaged::word(9).open()));
    rest(&mut window);
    let doc = vm(&window).doc;
    let go = CommandRequest::of::<GoTo>(GoToParams { doc, page: 4, offset_pt: None, is_smooth: false });
    window.state_mut().k.run(go).unwrap();
    rest(&mut window);
    // Twice the size, from the middle of the document
    let zoom = CommandRequest::of::<Zoom>(ZoomParams { doc, change: ZoomChange::To(2.0) });
    window.state_mut().k.run(zoom).unwrap();
    rest(&mut window);
    // 96 / 72 CSS px per point at zoom 1
    assert!((vm(&window).css_per_pt - 2.0 * 96.0 / 72.0).abs() < 1e-9);
    assert!((3..=5).contains(&state(&window).current), "{}", state(&window).current);
}

#[test]
fn slides_are_called_slides_and_without_a_document_there_is_no_screen() {
    let mut window = window(kernel(|| FakeSlides::new(3, &[], &[]).open()));
    // The kind comes from the engine, not from the name
    assert_eq!(vm(&window).noun, PageNoun::Slide);
    assert_eq!(vm(&self::window(kernel(|| FakePaged::word(1).open()))).noun, PageNoun::Page);
    window.state_mut().k.run(CommandRequest::of::<CloseAll>(())).unwrap();
    assert!(paged_screen_vm(&window.state().k.kernel.read()).is_none());
}

// The bars, the sidebar and the keys

/// The screen without its pages: what is around them, and what the window remembers.
struct Bars {
    k: TestKernel,
    ui: PagedUi,
    size: Breakpoint,
}

impl Bars {
    fn new(size: Breakpoint) -> Self {
        // Nine pages, the first one is read
        Self { k: kernel(|| FakePaged::word(9).open()), ui: PagedUi::default(), size }
    }

    /// Five slides.
    fn of_slides() -> Self {
        let k = kernel(|| FakeSlides::new(5, &[], &[]).open());
        Self { k, ui: PagedUi::default(), size: Breakpoint::Desktop }
    }

    fn vm(&mut self) -> ChromeVm {
        chrome_vm(&self.k.kernel.read(), &mut self.ui, self.size).unwrap()
    }

    /// Does what the user asked for; what the screen cannot do itself is the answer.
    fn act(&mut self, event: ScreenEvent) -> Option<PagedAction> {
        let (vm, mut out) = (self.vm(), Vec::new());
        let left = answer(event, &vm, &mut self.ui, &mut out);
        // Every command is known, and none fails
        for request in out {
            assert!(self.k.run(request).unwrap().iter().all(|outcome| outcome.result.is_ok()));
        }
        left
    }

    fn key(&mut self, key: Command) -> Option<PagedAction> {
        let event = event_of_key(key, &self.vm()).unwrap();
        self.act(event)
    }

    fn settings(&self) -> ViewSettings {
        self.k.kernel.read().slice::<ViewSettings>().unwrap().clone()
    }
}

#[test]
fn keys_move_through_the_pages_and_stop_at_both_ends() {
    // The list is on screen, because the page being read follows what it shows
    let mut window = window(kernel(|| FakePaged::word(9).open()));
    rest(&mut window);
    let steps = [
        (Command::LastPage, 8),
        (Command::NextPage, 8),
        (Command::PreviousPage, 7),
        (Command::FirstPage, 0),
        (Command::PreviousPage, 0),
    ];
    // Each key goes on from the page of the key before
    for (key, page) in steps {
        let (mut ui, mut out) = (PagedUi::default(), Vec::new());
        let vm = chrome_vm(&window.state().k.kernel.read(), &mut ui, Breakpoint::Desktop).unwrap();
        answer(event_of_key(key, &vm).unwrap(), &vm, &mut ui, &mut out);
        // As the shell does it after the frame, and then the list scrolls
        window.state_mut().k.run(out.remove(0)).unwrap();
        rest(&mut window);
        assert_eq!(state(&window).current, page, "{key:?}");
    }
}

#[test]
fn an_arrow_after_a_click_scrolls_pages_and_is_left_for_the_window_on_slides() {
    let is_left = |k: TestKernel| {
        let mut window = window(k);
        rest(&mut window);
        // The click gives the list the focus
        let at = pos2(400.0, 300.0);
        window.hover_at(at);
        window.drag_at(at);
        window.drop_at(at);
        window.run_steps(2);
        window.key_down(Key::ArrowDown);
        window.step();
        window.ctx.input(|input| input.key_pressed(Key::ArrowDown))
    };
    assert!(!is_left(kernel(|| FakePaged::word(9).open())));
    // The window goes to the next slide with it
    assert!(is_left(kernel(|| FakeSlides::new(5, &[], &[]).open())));
}

#[test]
fn go_to_opens_by_key_and_closes_with_its_document() {
    let mut bars = Bars::new(Breakpoint::Desktop);
    bars.key(Command::Goto);
    assert!(bars.vm().is_goto_open);
    // As Enter and Escape do in the popover
    bars.act(ScreenEvent::Do(PagedAction::CloseGoto));
    assert!(!bars.vm().is_goto_open);
    // Left open, and another document comes to the front
    bars.key(Command::Goto);
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    bars.k.platform.files.add("/b.docx", "b.docx", &file);
    bars.k.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/b.docx".into()] })).unwrap();
    let vm = bars.vm();
    assert_eq!((vm.name.as_str(), vm.is_goto_open), ("b.docx", false));
}

#[test]
fn the_sidebar_is_a_saved_preference_on_a_wide_window_and_a_drawer_on_others() {
    let mut wide = Bars::new(Breakpoint::Desktop);
    assert!(wide.vm().sidebar.is_some_and(|sidebar| !sidebar.drawer));
    // Kept for the next start as well
    wide.act(ScreenEvent::Do(PagedAction::ToggleSidebar));
    assert!(wide.vm().sidebar.is_none() && !wide.settings().show_sidebar);
    // A tablet starts with the page alone, and does not change the preference
    let mut tablet = Bars::new(Breakpoint::Tablet);
    assert!(tablet.vm().sidebar.is_none());
    tablet.act(ScreenEvent::Do(PagedAction::ToggleSidebar));
    assert!(tablet.vm().sidebar.is_some_and(|sidebar| sidebar.drawer));
    tablet.act(ScreenEvent::CloseDrawer);
    assert!(tablet.vm().sidebar.is_none() && tablet.settings().show_sidebar);
}

#[test]
fn the_more_menu_changes_the_preferences_and_the_document() {
    let mut bars = Bars::new(Breakpoint::Desktop);
    let doc = bars.vm().doc;
    // The layout reaches the document through the preferences
    bars.act(ScreenEvent::More(MoreAction::Layout(PageLayoutMode::Single)));
    bars.act(ScreenEvent::More(MoreAction::Paper(PaperTheme::Sepia)));
    let settings = bars.settings();
    assert_eq!((settings.layout, settings.paper), (PageLayoutMode::Single, PaperTheme::Sepia));
    let mode = bars.k.kernel.read().document::<View>(doc).unwrap().mode;
    assert_eq!(mode, PageLayoutMode::Single);
    // The status bar names it, until it is hidden
    assert_eq!(bars.vm().status, Some(("Page 1 of 9".to_owned(), Some("Single page".to_owned()))));
    bars.act(ScreenEvent::More(MoreAction::Status(false)));
    assert_eq!(bars.vm().status, None);
    // A preference of sheets, saved like the others
    bars.act(ScreenEvent::More(MoreAction::Gridlines(false)));
    assert!(!bars.settings().show_gridlines);
    // The dialogs belong to another feature
    bars.act(ScreenEvent::More(MoreAction::Properties));
    assert_eq!(bars.k.kernel.read().slice::<Dialogs>().unwrap().panel, Some(Panel::Properties));
}

#[test]
fn zoom_keys_change_the_zoom_and_full_screen_goes_back_to_the_window() {
    let mut bars = Bars::new(Breakpoint::Desktop);
    bars.act(ScreenEvent::Do(PagedAction::SetZoom(1.0)));
    assert_eq!((bars.vm().zoom.zoom, bars.vm().fit), (1.0, FitMode::None));
    // A step from a fixed zoom, then a fit again
    bars.key(Command::ZoomIn);
    assert!(bars.vm().zoom.zoom > 1.0);
    bars.act(ScreenEvent::Do(PagedAction::SetFit(FitMode::Page)));
    assert_eq!(bars.vm().fit, FitMode::Page);
    // Only the window can do this
    assert_eq!(bars.act(ScreenEvent::Do(PagedAction::Fullscreen)), Some(PagedAction::Fullscreen));
}

/// What a click on the search button of the top bar means.
fn search_button(is_search_open: bool) -> Vec<ScreenEvent> {
    let k = kernel(|| FakePaged::word(1).open());
    let mut vm = chrome_vm(&k.kernel.read(), &mut PagedUi::default(), Breakpoint::Desktop).unwrap();
    vm.is_search_open = is_search_open;
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    let builder = Harness::builder().with_size(vec2(900.0, 300.0));
    let mut window = builder.with_context_setup(move |ctx| ctx.set_fonts(fonts)).build_ui_state(
        // Only the bar matters here
        move |ui, out| render_document_screen(ui, LOOK, &vm, |_| (), |_, _| None, |_| (), out),
        Vec::new(),
    );
    // The bar measures itself in the first frame
    window.run_steps(2);
    window.get(by().predicate(|node| node.author_id() == Some("search-toggle"))).click();
    window.run_steps(3);
    window.state().clone()
}

#[test]
fn an_open_search_is_closed_by_its_button_and_by_escape() {
    assert_eq!(search_button(false), [ScreenEvent::Do(PagedAction::OpenSearch)]);
    assert_eq!(search_button(true), [ScreenEvent::Do(PagedAction::CloseSearch)]);
    // Escape has nothing to close without it
    let k = kernel(|| FakePaged::word(1).open());
    let mut vm = chrome_vm(&k.kernel.read(), &mut PagedUi::default(), Breakpoint::Desktop).unwrap();
    assert_eq!(event_of_key(Command::Escape, &vm), None);
    // With it, the key and the button do the same
    vm.is_search_open = true;
    assert_eq!(event_of_key(Command::Escape, &vm), Some(ScreenEvent::Do(PagedAction::CloseSearch)));
}

#[test]
fn recalculate_asks_the_sheet_feature_by_name() {
    let (doc, mut out) = (Bars::new(Breakpoint::Desktop).vm().doc, Vec::new());
    choose(MoreAction::Recalc, doc, &mut out);
    // Nobody here knows the command, so only its name is looked at
    assert_eq!(out.iter().map(CommandRequest::id).collect::<Vec<_>>(), ["sheet.recalc"]);
}

// Slides

#[test]
fn slides_have_words_of_their_own_and_neither_tabs_nor_a_layout() {
    let vm = Bars::of_slides().vm();
    assert_eq!(vm.status, Some(("Slide 1 of 5".to_owned(), None)));
    assert_eq!(vm.sidebar.map(|sidebar| sidebar.tab), Some(None));
    // Pages keep both
    assert!(Bars::new(Breakpoint::Desktop).vm().sidebar.unwrap().tab.is_some());
}

#[test]
fn notes_and_grid_open_and_close_by_key_and_by_menu() {
    let mut bars = Bars::of_slides();
    // Notes, then grid
    let state = |bars: &mut Bars| (bars.vm().is_notes_open, bars.vm().is_grid_open);
    assert_eq!(state(&mut bars), (false, false));
    bars.key(Command::ToggleNotes);
    assert_eq!(state(&mut bars), (true, false));
    bars.act(ScreenEvent::More(MoreAction::SlideGrid));
    assert_eq!(state(&mut bars), (true, true));
    // Escape closes the grid before Go to, and never the notes
    bars.key(Command::Goto);
    bars.key(Command::Escape);
    assert_eq!((state(&mut bars), bars.vm().is_goto_open), ((true, false), true));
    bars.key(Command::Escape);
    assert!(!bars.vm().is_goto_open);
    bars.act(ScreenEvent::More(MoreAction::Notes));
    bars.key(Command::ToggleGrid);
    assert_eq!(state(&mut bars), (false, true));
}

#[test]
fn the_show_starts_by_two_keys_and_only_for_slides() {
    let mut bars = Bars::of_slides();
    let vm = bars.vm();
    // F11 fills the screen with the show, not with the window
    for key in [Command::Present, Command::Fullscreen] {
        assert_eq!(event_of_key(key, &vm), Some(ScreenEvent::Present), "{key:?}");
    }
    let mut out = Vec::new();
    assert_eq!(answer(ScreenEvent::Present, &vm, &mut bars.ui, &mut out), None);
    // Nobody here knows the command, so it is looked at and not run
    assert_eq!(out[0].id(), "show.start");
    let pages = Bars::new(Breakpoint::Desktop).vm();
    assert_eq!(event_of_key(Command::Present, &pages), None);
    assert_eq!(event_of_key(Command::ToggleNotes, &pages), None);
    assert_eq!(event_of_key(Command::Fullscreen, &pages), Some(ScreenEvent::Do(PagedAction::Fullscreen)));
}
