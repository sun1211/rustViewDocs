//! The home screen: what it shows for each state, and what a click asks for.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;

use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use vd_contracts::{EngineCapabilities, KindCapabilities, OpenDocuments};
use vd_feature_documents::ui::{HomeEvent, HomeVm, Times, answer, home_vm, render_home};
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
    let platform = FakePlatform::default();
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    platform.files.add("/secret/a.docx", "a.docx", &file);
    // Word files only
    let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
    let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
    // The engine is not what is tested here
    let engine = FakeEngine::default().with_capabilities(capabilities);
    let engine = engine.with_open(|_, _| Ok(FakePaged::word(1).open()));
    let limits = limits_for(LimitsProfile::Desktop);
    let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
    let builder = builder.feature(DocumentsFeature::new(limits)).feature(InteractionFeature);
    builder.feature(SettingsFeature).feature(RecentsFeature).build().unwrap()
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
            render_home(ui, LOOK, &vm, times, out);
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
