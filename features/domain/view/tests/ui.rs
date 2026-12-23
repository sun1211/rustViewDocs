//! The screen of pages with the real kernel: what it reports, and where it scrolls to.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::vec2;
use egui_kittest::Harness;
use vd_contracts::{EngineCapabilities, EngineDocument, KindCapabilities};
use vd_feature_documents::{CloseAll, DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::InteractionFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_render::RenderFeature;
use vd_feature_settings::SettingsFeature;
use vd_feature_view::ui::{PagedScreenVm, paged_screen_vm, render_paged_screen};
use vd_feature_view::{GoTo, GoToParams, View, ViewFeature, Zoom, ZoomChange, ZoomParams};
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{FakePaged, FakeSlides};
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};
use vd_ui_kit::paged_list::PageNoun;
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::Look;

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
