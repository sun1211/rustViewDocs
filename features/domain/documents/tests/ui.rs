//! The home screen: what it shows for each state, and what a click asks for.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;

use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use vd_contracts::{EngineCapabilities, KindCapabilities, OpenDocuments};
use vd_feature_documents::ui::{
    HomeEvent, HomeVm, Times, answer, banner_vm, home_vm, render_document_banner, render_home, render_tabs, tabs_vm,
};
use vd_feature_documents::{DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::InteractionFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_settings::SettingsFeature;
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::CommandRequest;
use vd_platform::PickRequest;
use vd_platform::fake::{FAKE_LOCAL, FakePlatform};
use vd_test_support::documents::FakePaged;
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::{EmptyStateEvent, ErrorStateEvent, Look};

const LOOK: Look = Look { theme: AppTheme::Light, reduced_motion: false };

/// The features of an open, with one file that opens.
fn app() -> TestKernel {
    // As if it was chosen in the picker
    let platform = FakePlatform::default();
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    platform.files.add("/secret/a.docx", "a.docx", &file);
    app_on(platform)
}

fn app_on(platform: FakePlatform) -> TestKernel {
    // Word files only
    let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
    let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
    // The engine is not what is tested here
    let engine = FakeEngine::default().with_capabilities(capabilities);
    let engine = engine.with_open(|_, _| Ok(FakePaged::word(1).open()));
    let limits = limits_for(LimitsProfile::Desktop);
    let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
    let documents = DocumentsFeature::new(limits);
    let changes = documents.changes();
    let builder = builder.feature(documents).feature(InteractionFeature);
    let k = builder.feature(SettingsFeature).feature(RecentsFeature).build().unwrap();
    // Else no change of a file is heard of
    changes.report_to(k.kernel.inbox());
    k
}

fn vm(k: &TestKernel) -> HomeVm {
    home_vm(&k.kernel.read())
}

fn open(path: &str) -> CommandRequest {
    CommandRequest::of::<Open>(OpenParams { paths: vec![path.into()] })
}

/// Answers a click and runs what it asked for; the names of the commands.
fn click(k: &mut TestKernel, event: HomeEvent) -> Vec<String> {
    let mut out = Vec::new();
    answer(event, &*k.platform.dialogs, &mut out).unwrap();
    // Told apart by their ids
    let names = out.iter().map(|request| request.id().to_owned()).collect();
    for request in out {
        // None of them may be refused
        let outcomes = k.run(request).unwrap();
        assert!(outcomes[0].result.is_ok(), "{outcomes:?}");
    }
    names
}

fn names(k: &TestKernel) -> Vec<String> {
    k.kernel.read().slice::<OpenDocuments>().unwrap().list.iter().map(|document| document.name.clone()).collect()
}

#[test]
fn an_open_shows_the_skeleton_then_the_document_and_the_file_becomes_recent() {
    let mut k = app();
    assert_eq!(vm(&k), HomeVm::Empty { recents: Vec::new() });
    // Not settled: the file is still being looked at
    k.kernel.inbox().post(open("/secret/a.docx"), vd_contracts::Origin::Ui);
    k.kernel.pump();
    assert_eq!(vm(&k), HomeVm::Opening);
    k.settle().unwrap();
    assert_eq!(names(&k), ["a.docx"]);
    // Closed again: the home screen lists it, without its folder
    k.run(CommandRequest::of::<vd_feature_documents::CloseAll>(())).unwrap();
    let HomeVm::Empty { recents } = vm(&k) else { panic!("not the home screen") };
    assert_eq!(recents.iter().map(|recent| recent.name.as_str()).collect::<Vec<_>>(), ["a.docx"]);
    assert!(!format!("{recents:?}").contains("secret"), "{recents:?}");
    // From the list, by its token
    let id = recents[0].source_id.clone();
    assert_eq!(click(&mut k, HomeEvent::Home(EmptyStateEvent::OpenRecent(id))), ["recents.open"]);
    assert_eq!(names(&k), ["a.docx"]);
    assert_eq!(click(&mut k, HomeEvent::Home(EmptyStateEvent::ClearRecents)), ["recents.clear"]);
    k.run(CommandRequest::of::<vd_feature_documents::CloseAll>(())).unwrap();
    assert_eq!(vm(&k), HomeVm::Empty { recents: Vec::new() });
}

#[test]
fn a_failed_open_stays_until_it_is_tried_again_or_another_file_is_chosen() {
    let mut k = app();
    // Gone: nothing to try again
    k.run(open("/secret/gone.docx")).unwrap();
    let HomeVm::Failed { can_retry, .. } = vm(&k) else { panic!("{:?}", vm(&k)) };
    assert!(!can_retry);
    // Damaged: the same file can be tried again, and fails again
    k.platform.files.add("/secret/bad.docx", "bad.docx", b"PK no package");
    k.run(open("/secret/bad.docx")).unwrap();
    let failed = vm(&k);
    assert!(matches!(failed, HomeVm::Failed { can_retry: true, .. }), "{failed:?}");
    assert_eq!(click(&mut k, HomeEvent::Failure(ErrorStateEvent::Retry)), ["documents.retry"]);
    assert_eq!(vm(&k), failed);
    // Another file: the picker comes, and a cancelled one leads back to the home screen
    k.platform.dialogs.answer(None);
    assert_eq!(click(&mut k, HomeEvent::Failure(ErrorStateEvent::Choose)), ["documents.dismissFailure"]);
    assert_eq!(vm(&k), HomeVm::Empty { recents: Vec::new() });
    assert_eq!(k.platform.dialogs.calls().len(), 1);
}

#[test]
fn open_asks_for_every_format_that_opens_and_takes_several_files() {
    let mut k = app();
    k.platform.files.add("/secret/b.docx", "b.docx", b"PK no package");
    k.platform.dialogs.answer(Some(vec![PathBuf::from("/secret/a.docx"), PathBuf::from("/secret/b.docx")]));
    assert_eq!(click(&mut k, HomeEvent::Home(EmptyStateEvent::Open)), ["documents.open"]);
    assert_eq!(names(&k), ["a.docx"]);
    // One extension of each kind, and none of a format that is known and not read
    let [PickRequest { extensions, multiple: true }] = &k.platform.dialogs.calls()[..] else { panic!("one picker") };
    for extension in ["docx", "xlsx", "pptx", "pdf", "txt"] {
        assert!(extensions.iter().any(|offered| offered == extension), "{extension}: {extensions:?}");
    }
    assert!(!extensions.iter().any(|offered| offered == "ppt"), "{extensions:?}");
    // Cancelled: no command at all
    k.platform.dialogs.answer(None);
    assert_eq!(click(&mut k, HomeEvent::Home(EmptyStateEvent::Open)), Vec::<String>::new());
}

/// Draws a home screen and clicks on the widget with this test id.
fn drawn(vm: HomeVm, id: &str) -> Vec<HomeEvent> {
    // The fonts of the app, or a label has no width
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    let mut harness = Harness::builder().with_context_setup(move |ctx| ctx.set_fonts(fonts)).build_ui_state(
        move |ui, out: &mut Vec<HomeEvent>| {
            let times = Times { now: FAKE_LOCAL, to_local: &|_| FAKE_LOCAL };
            render_home(ui, LOOK, &vm, times, false, out);
        },
        Vec::new(),
    );
    // Laid out, then clicked
    harness.run_steps(3);
    harness.get(by().predicate(|node| node.author_id() == Some(id))).click();
    harness.run_steps(3);
    harness.into_state()
}

#[test]
fn each_state_is_drawn_with_its_buttons() {
    let mut k = app();
    k.run(open("/secret/a.docx")).unwrap();
    k.run(CommandRequest::of::<vd_feature_documents::CloseAll>(())).unwrap();
    let HomeVm::Empty { recents } = vm(&k) else { panic!("not the home screen") };
    let id = recents[0].source_id.clone();
    let home = || HomeVm::Empty { recents: recents.clone() };
    // The home screen and the skeleton
    assert_eq!(drawn(home(), "open-file-button"), [HomeEvent::Home(EmptyStateEvent::Open)]);
    assert_eq!(drawn(home(), "recent-item"), [HomeEvent::Home(EmptyStateEvent::OpenRecent(id))]);
    assert_eq!(drawn(HomeVm::Opening, "opening-skeleton"), []);
    // The two buttons of a failure
    k.platform.files.add("/secret/bad.docx", "bad.docx", b"PK no package");
    k.run(open("/secret/bad.docx")).unwrap();
    assert_eq!(drawn(vm(&k), "error-retry"), [HomeEvent::Failure(ErrorStateEvent::Retry)]);
    assert_eq!(drawn(vm(&k), "error-choose"), [HomeEvent::Failure(ErrorStateEvent::Choose)]);
}

// The strip of tabs and the banner

/// Two documents, drawn as the app draws the strip and the banner; the commands are run after the frame.
struct Tabs {
    k: TestKernel,
    adds: usize,
}

fn two_tabs() -> Harness<'static, Tabs> {
    let platform = FakePlatform::default();
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    for name in ["a.docx", "b.docx"] {
        platform.files.add(&format!("/secret/{name}"), name, &file);
    }
    let mut k = app_on(platform);
    // The second one is in front
    for path in ["/secret/a.docx", "/secret/b.docx"] {
        assert!(k.run(open(path)).unwrap()[0].result.is_ok());
    }
    // A text without its font cannot be measured
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    let builder = Harness::builder().with_context_setup(move |ctx| ctx.set_fonts(fonts));
    let mut window = builder.build_ui_state(
        |ui, state: &mut Tabs| {
            let mut out = Vec::new();
            let view = state.k.kernel.read();
            let Some(vm) = tabs_vm(&view) else { return };
            state.adds += usize::from(render_tabs(ui, LOOK, &vm, false, &mut out));
            // The banner is that of the document in front
            let doc = view.slice::<OpenDocuments>().unwrap().active.unwrap();
            banner_vm(&view, doc).into_iter().for_each(|vm| render_document_banner(ui, LOOK, vm, doc, false, &mut out));
            drop(view);
            out.into_iter().for_each(|request| assert!(state.k.run(request).unwrap()[0].result.is_ok()));
        },
        Tabs { k, adds: 0 },
    );
    // The strip measures itself in the first frames
    window.run_steps(3);
    window
}

fn click_nth(window: &mut Harness<'_, Tabs>, id: &str, nth: usize) {
    // A real click, at the middle
    let at = window.get_all(by().predicate(|node| node.author_id() == Some(id))).nth(nth).unwrap().rect().center();
    window.hover_at(at);
    window.drag_at(at);
    window.drop_at(at);
    window.run_steps(3);
}

/// The name of each tab, whether it is the active one and whether its file has changed.
fn strip(window: &Harness<'_, Tabs>) -> Vec<(String, bool, bool)> {
    let vm = tabs_vm(&window.state().k.kernel.read());
    let tabs = vm.map(|vm| vm.tabs).unwrap_or_default();
    tabs.into_iter().map(|tab| (tab.name, tab.active, tab.changed)).collect()
}

fn tab(name: &str, active: bool, changed: bool) -> (String, bool, bool) {
    (name.to_owned(), active, changed)
}

#[test]
fn a_tab_shows_its_document_its_cross_closes_it_and_plus_is_left_for_the_window() {
    let mut window = two_tabs();
    assert_eq!(strip(&window), [tab("a.docx", false, false), tab("b.docx", true, false)]);
    click_nth(&mut window, "doc-tab-select", 0);
    assert_eq!(strip(&window), [tab("a.docx", true, false), tab("b.docx", false, false)]);
    // The file picker belongs to the window
    click_nth(&mut window, "tab-add", 0);
    assert_eq!((window.state().adds, strip(&window).len()), (1, 2));
    // The cross of the other one, then the last: no strip at home
    click_nth(&mut window, "doc-tab-close", 1);
    assert_eq!(strip(&window), [tab("a.docx", true, false)]);
    click_nth(&mut window, "doc-tab-close", 0);
    assert!(tabs_vm(&window.state().k.kernel.read()).is_none());
}

#[test]
fn a_changed_file_has_a_dot_and_its_banner_reloads_it_or_goes_away() {
    let mut window = two_tabs();
    let banners = |window: &Harness<'_, Tabs>| {
        window.query_all(by().predicate(|node| node.author_id() == Some("banner"))).count()
    };
    // A document that was read again goes to the end of the strip
    for (button, place) in [("banner-dismiss", 0), ("banner-action", 1)] {
        // In the background: a dot, and no banner above the other document
        click_nth(&mut window, "doc-tab-select", 1);
        window.state().k.platform.files.touch("/secret/a.docx");
        window.state_mut().k.settle().unwrap();
        window.run_steps(3);
        assert_eq!((strip(&window)[0].2, banners(&window)), (true, 0), "{button}");
        // In front it can be answered
        click_nth(&mut window, "doc-tab-select", 0);
        assert_eq!(banners(&window), 1, "{button}");
        click_nth(&mut window, button, 0);
        // Neither a dot nor a banner is left
        assert_eq!((strip(&window)[place].clone(), banners(&window)), (tab("a.docx", true, false), 0), "{button}");
        assert_eq!(strip(&window).len(), 2);
    }
}

#[test]
fn a_file_that_is_still_opening_has_a_name_in_the_strip_and_no_tab() {
    let mut k = two_tabs().into_state().k;
    // Not settled: the file is still being looked at
    k.kernel.inbox().post(open("/secret/a.docx"), vd_contracts::Origin::Ui);
    k.kernel.pump();
    let vm = tabs_vm(&k.kernel.read()).unwrap();
    assert_eq!((vm.tabs.len(), vm.opening), (2, vec!["a.docx".to_owned()]));
}

// From `$SRC` screens/chrome.tsx `renderBanner`: the bar has the place of the banner while a file opens
#[test]
fn the_loading_bar_stands_over_an_open_document_before_its_banner() {
    let mut window = two_tabs();
    let shown = |window: &Harness<'_, Tabs>| {
        ["loading-bar", "banner"]
            .map(|id| window.query_all(by().predicate(|node| node.author_id() == Some(id))).count())
    };
    // The document in front has changed
    window.state().k.platform.files.touch("/secret/b.docx");
    window.state_mut().k.settle().unwrap();
    window.run_steps(3);
    assert_eq!(shown(&window), [0, 1]);
    // Another file is on its way: not settled, so it is still being looked at
    window.state().k.kernel.inbox().post(open("/secret/a.docx"), vd_contracts::Origin::Ui);
    window.state_mut().k.kernel.pump();
    window.step();
    assert_eq!(shown(&window), [1, 0]);
    // The question about the change is still there afterwards
    window.state_mut().k.settle().unwrap();
    click_nth(&mut window, "doc-tab-select", 1);
    assert_eq!(shown(&window), [0, 1]);
}
