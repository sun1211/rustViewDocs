//! The slide show over the window: the slide on the stage, the keys, the controls, and audio and video.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{Color32, CursorIcon, Event, Key, Rect, Shape, TextureId, Ui, ViewportId, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use vd_contracts::{DocId, EngineCapabilities, KindCapabilities, MediaItem, MediaKind, OpenDocuments, RectPt};
use vd_feature_documents::{Close, DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::InteractionFeature;
use vd_feature_notifications::NotificationsFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_settings::SettingsFeature;
use vd_feature_slide_show::ui::{NotesAsk, ShowUi, end_show, hidden_slides, render_show, render_with_notes, show_vm};
use vd_feature_slide_show::{Play, PlayParams, Show, SlideShowFeature, Slides, Start, StartParams, Stop};
use vd_feature_view::ViewFeature;
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::FakeSlides;
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::Look;

/// What the test window keeps free at its edges.
const MARGIN: f32 = 8.0;
const LOOK: Look = Look { theme: AppTheme::Light, reduced_motion: false };

struct Screen {
    k: TestKernel,
    doc: DocId,
    state: ShowUi,
    /// The commands of all frames.
    asked: Vec<String>,
}

type Window = Harness<'static, Screen>;

impl Screen {
    fn run(&mut self, request: CommandRequest) {
        // Nothing that it caused may go wrong unseen
        for outcome in self.k.run(request).unwrap() {
            assert!(outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
        }
    }

    /// Slide and click on screen.
    fn at(&self) -> Option<(u32, u32)> {
        let running = self.k.kernel.read().slice::<Show>().unwrap().running.clone();
        running.map(|running| (running.step.slide, running.step.click))
    }

    fn start(&mut self, slide: u32) {
        let options = vd_contracts::ShowStartOptions { from_slide: Some(slide), ..Default::default() };
        self.run(CommandRequest::of::<Start>(StartParams { doc: self.doc, options, use_timings: true }));
    }

    /// The copies that a player has now, by type.
    fn copies(&self) -> Vec<String> {
        self.k.platform.media.copies().into_iter().map(|(mime, _)| mime).collect()
    }
}

/// One frame as the app draws it, and then the commands it asked for.
fn draw(ui: &mut Ui, screen: &mut Screen) {
    let mut out = Vec::new();
    // The next show starts afresh
    match show_vm(&screen.k.kernel.read()) {
        Some(vm) => render_show(ui, LOOK, &vm, &mut screen.state, &mut out),
        None => end_show(&mut screen.state),
    }
    // As the shell does it after the frame
    screen.asked.extend(out.iter().map(|request| request.id().to_owned()));
    out.into_iter().for_each(|request| screen.run(request));
}

fn media(kind: MediaKind, mime: &str, rect: RectPt) -> MediaItem {
    MediaItem { id: mime.into(), kind, mime: mime.into(), rect, bytes: vec![1, 2, 3].into() }
}

/// Four slides of 720 by 540 points: the second is hidden, the first has two clicks, a video and a low strip of audio.
fn window(pixels_per_point: f32) -> Window {
    let platform = FakePlatform::default();
    // A valid package; the engine decides what is in it
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    platform.files.add("/a.docx", "a.docx", &file);
    let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
    let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
    let engine = FakeEngine::default().with_capabilities(capabilities).with_open(|_, _| {
        let mut slides = FakeSlides::new(4, &[1], &[(0, 2)]);
        slides.media = vec![
            media(MediaKind::Video, "video/mp4", RectPt { x: 90.0, y: 90.0, w: 180.0, h: 90.0 }),
            media(MediaKind::Audio, "audio/mpeg", RectPt { x: 360.0, y: 270.0, w: 90.0, h: 9.0 }),
        ];
        Ok(slides.open())
    });
    // The features an open needs and the one under test
    let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
    let builder = builder.feature(DocumentsFeature::new(limits_for(LimitsProfile::Desktop)));
    let builder = builder.feature(InteractionFeature).feature(SettingsFeature).feature(RecentsFeature);
    let builder = builder.feature(ViewFeature).feature(NotificationsFeature).feature(SlideShowFeature);
    let mut k = builder.build().unwrap();
    k.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
    let doc = k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    let screen = Screen { k, doc, state: ShowUi::default(), asked: Vec::new() };
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    // A little wider than a slide, so there is stage at its sides
    let window = Harness::builder().with_size(vec2(900.0, 600.0)).with_pixels_per_point(pixels_per_point);
    window.with_step_dt(0.02).with_context_setup(move |ctx| ctx.set_fonts(fonts)).build_ui_state(draw, screen)
}

/// The show at a slide, drawn.
fn showing(slide: u32) -> Window {
    let mut h = window(1.0);
    h.state_mut().start(slide);
    // The size is told, the frame is drawn, the bar has measured itself
    h.run_steps(3);
    h
}

fn count(h: &Window, id: &str) -> usize {
    h.query_all(by().predicate(|node| node.author_id() == Some(id))).count()
}

fn rect(h: &Window, id: &str) -> Rect {
    h.get(by().predicate(|node| node.author_id() == Some(id))).rect()
}

fn click_at(h: &mut Window, x: f32, y: f32) {
    // Down and up in frames of their own
    h.event(Event::PointerMoved(pos2(x, y)));
    for pressed in [true, false] {
        let modifiers = Default::default();
        let button = eframe::egui::PointerButton::Primary;
        // The left button
        h.event(Event::PointerButton { pos: pos2(x, y), button, pressed, modifiers });
        h.step();
    }
    h.run_steps(2);
}

fn click(h: &mut Window, id: &str) {
    let middle = rect(h, id).center();
    click_at(h, middle.x, middle.y);
}

/// The colour below the controls.
fn bar_colour(h: &Window) -> Color32 {
    let bar = rect(h, "show-bar");
    let is_bar = |shape: &Shape| match shape {
        // Its place is moved to whole pixels
        Shape::Rect(shape) if (shape.rect.center() - bar.center()).length() < 1.0 => Some(shape.fill),
        _ => None,
    };
    h.output().shapes.iter().find_map(|clipped| is_bar(&clipped.shape)).unwrap_or(Color32::TRANSPARENT)
}

#[test]
fn a_slide_fills_the_stage_in_whole_pixels_and_keeps_its_shape() {
    // 600 points of height are 540 of the slide
    let h = showing(0);
    assert_eq!(count(&h, "slideshow"), 1);
    assert_eq!(rect(&h, "show-root"), Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0)));
    assert_eq!(rect(&h, "show-canvas"), Rect::from_min_size(pos2(50.0, 0.0), vec2(800.0, 600.0)));
    let frame = h.state().k.kernel.read().slice::<Show>().unwrap().running.clone().unwrap().frame.unwrap();
    assert_eq!((frame.width, frame.height), (800, 600));
    // On a screen of 1.5 the engine draws half as many pixels more, and the slide is as large
    let mut h = window(1.5);
    h.state_mut().start(0);
    h.run_steps(3);
    let frame = h.state().k.kernel.read().slice::<Show>().unwrap().running.clone().unwrap().frame.unwrap();
    assert_eq!((frame.width, frame.height), (1200, 900));
    assert!((rect(&h, "show-canvas").width() - 800.0).abs() < 1.0);
}

#[test]
fn a_row_of_pixels_that_the_slide_fills_by_half_is_left_out() {
    let mut h = window(1.0);
    // 934 pixels of width make 700.5 of height
    h.set_size(vec2(1000.0, 701.0));
    h.state_mut().start(0);
    h.run_steps(3);
    let seen = h.output().shapes.iter().find(|clipped| clipped.shape.texture_id() != TextureId::default());
    assert_eq!(seen.unwrap().clip_rect.size(), vec2(934.0, 700.0));
}

#[test]
fn the_keys_of_a_show_step_jump_and_leave() {
    let mut h = showing(2);
    // Slide 3 has no clicks and the second is hidden, so one step leaves it either way
    for key in [Key::ArrowRight, Key::ArrowDown, Key::PageDown, Key::Space, Key::Enter] {
        h.state_mut().start(2);
        h.key_press(key);
        h.run_steps(2);
        assert_eq!(h.state().at(), Some((3, 0)), "{key:?}");
    }
    for key in [Key::ArrowLeft, Key::ArrowUp, Key::PageUp, Key::Backspace] {
        h.state_mut().start(2);
        h.key_press(key);
        h.run_steps(2);
        assert_eq!(h.state().at().map(|(slide, _)| slide), Some(0), "{key:?}");
    }
    // The ends
    for (key, slide) in [(Key::End, 3), (Key::Home, 0)] {
        h.key_press(key);
        h.run_steps(2);
        assert_eq!(h.state().at(), Some((slide, 0)), "{key:?}");
    }
    // A letter means nothing here
    h.key_press(Key::G);
    h.run_steps(2);
    assert_eq!(h.state().at(), Some((0, 0)));
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert_eq!((h.state().at(), count(&h, "show-root"), count(&h, "slideshow")), (None, 0, 0));
}

#[test]
fn a_key_after_a_click_on_a_button_makes_one_step() {
    let mut h = showing(0);
    click(&mut h, "show-next");
    assert_eq!(h.state().at(), Some((0, 1)));
    // With the focus the button would take Space and Enter as a click
    h.get(by().predicate(|node| node.author_id() == Some("show-next"))).focus();
    h.run_steps(2);
    assert!(h.get(by().predicate(|node| node.author_id() == Some("show-next"))).is_focused());
    h.key_press(Key::Space);
    h.run_steps(2);
    assert_eq!(h.state().at(), Some((0, 2)));
    // The third step leaves the slide, past the hidden one
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state().at(), Some((2, 0)));
}

#[test]
fn a_click_steps_on_the_stage_and_the_slide_but_not_between_the_buttons() {
    let mut h = showing(0);
    // Beside the slide, and on it
    click_at(&mut h, 10.0, 10.0);
    assert_eq!(h.state().at(), Some((0, 1)));
    click_at(&mut h, 700.0, 100.0);
    assert_eq!(h.state().at(), Some((0, 2)));
    // On the number between the buttons
    click(&mut h, "show-count");
    assert_eq!(h.state().at(), Some((0, 2)));
    click(&mut h, "show-previous");
    assert_eq!(h.state().at(), Some((0, 1)));
    click(&mut h, "show-exit");
    assert_eq!(h.state().at(), None);
}

#[test]
fn the_controls_and_the_pointer_hide_after_a_rest_and_come_back() {
    let mut h = showing(0);
    let shown = bar_colour(&h);
    assert_ne!(shown, Color32::TRANSPARENT);
    // Frames of 20 ms: still there after 2 seconds, gone after 2.5 and the 150 ms of the fade
    h.run_steps(100);
    assert_eq!((bar_colour(&h), h.output().platform_output.cursor_icon), (shown, CursorIcon::Default));
    h.run_steps(40);
    assert_eq!((bar_colour(&h).a(), h.output().platform_output.cursor_icon), (0, CursorIcon::None));
    // A screen reader still finds them
    assert_eq!(count(&h, "show-count"), 1);
    h.event(Event::PointerMoved(pos2(300.0, 300.0)));
    h.run_steps(10);
    assert_eq!((bar_colour(&h), h.output().platform_output.cursor_icon), (shown, CursorIcon::Default));
    // The next show begins with its controls, however long the one before was left alone
    h.run_steps(150);
    h.key_press(Key::Escape);
    h.run_steps(2);
    h.state_mut().start(0);
    h.run_steps(3);
    assert_ne!(h.output().platform_output.cursor_icon, CursorIcon::None);
}

#[test]
fn a_show_at_rest_asks_for_nothing() {
    let mut h = showing(0);
    h.state_mut().asked.clear();
    h.run_steps(200);
    assert_eq!(h.state().asked, Vec::<String>::new());
    // Hidden and still, there is no next frame
    let root = h.output().viewport_output[&eframe::egui::ViewportId::ROOT].repaint_delay;
    assert!(root > std::time::Duration::from_secs(60), "{root:?}");
}

/// How long the window may rest after the last frame.
fn rest(h: &Window) -> Duration {
    h.output().viewport_output[&ViewportId::ROOT].repaint_delay
}

/// Moves the pointer so often before the next frame, and counts the frames until none is due at once.
fn frames_of_moves(h: &mut Window, moves: u16) -> u32 {
    let to = |step| Event::PointerMoved(pos2(300.0 + f32::from(step), 300.0));
    h.input_mut().events.extend((0..moves).map(to));
    let mut frames = 0;
    // Something that never rests would go on for ever
    while frames < 100 {
        h.step();
        frames += 1;
        // The next frame is not due soon: this was the last one
        if rest(h) > Duration::from_millis(100) {
            break;
        }
    }
    frames
}

// Ported: $SRC packages/ui-dom/test/render-counts.test.tsx "[F-UI-18] pointer moves over a slide show whose controls are
// showing do not re-render it, and the first move after it went idle does". `egui` draws a frame for any input and two
// more to be sure, so what is counted is the frames after those (README L9)
/// The frames that `egui` draws after any input.
const AFTER_INPUT: u32 = 3;

#[test]
fn f_ui_18_a_moving_pointer_draws_nothing_of_its_own() {
    let mut h = showing(0);
    h.run_steps(10);
    h.state_mut().asked.clear();
    // The controls are there: many moves cost what one costs, and the next frame is only due when the controls hide
    let shown = bar_colour(&h);
    assert_eq!((frames_of_moves(&mut h, 1), frames_of_moves(&mut h, 30)), (AFTER_INPUT, AFTER_INPUT));
    assert!(rest(&h) > Duration::from_secs(1), "{:?}", rest(&h));
    // After the rest they are hidden, and nothing is due any more
    h.run_steps(150);
    assert_eq!(bar_colour(&h).a(), 0);
    assert!(rest(&h) > Duration::from_secs(60), "{:?}", rest(&h));
    // The first move wakes them: that takes the frames of the fade, and the one after it takes none again
    let woken = frames_of_moves(&mut h, 1);
    assert!((AFTER_INPUT + 1..20).contains(&woken), "{woken} frames");
    assert_eq!((bar_colour(&h), frames_of_moves(&mut h, 10)), (shown, AFTER_INPUT));
    // And none of it was a command
    assert_eq!(h.state().asked, Vec::<String>::new());
}

// Ported: $SRC packages/ui-dom/test/slide-media.test.tsx "[F-UI-20] when the slide changes, the players drop their load first
// and the URLs are revoked after, once each". There are no blob URLs here: the copy for the player of the system takes their
// place (README D9), and the same is asked of it.
#[test]
fn f_ui_20_a_video_plays_in_a_copy_that_is_gone_when_the_slide_changes() {
    let mut h = showing(0);
    // 90 of 720 points are 100 of 800 pixels, beside a stage of 50
    assert_eq!(rect(&h, "slide-video"), Rect::from_min_size(pos2(150.0, 100.0), vec2(200.0, 100.0)));
    // Too low to be hit, so it is made higher
    assert_eq!(rect(&h, "slide-audio"), Rect::from_min_size(pos2(450.0, 300.0), vec2(100.0, 32.0)));
    // Nothing plays by itself
    assert_eq!(h.state().k.platform.media.played(), 0);
    click(&mut h, "slide-video");
    click(&mut h, "slide-audio");
    // Playing is no step of the show
    assert_eq!((h.state().copies(), h.state().at()), (vec!["video/mp4".into(), "audio/mpeg".into()], Some((0, 0))));
    // A click of the same slide keeps the player going
    h.key_press(Key::ArrowRight);
    h.run_steps(2);
    assert_eq!((h.state().copies().len(), h.state().at()), (2, Some((0, 1))));
    // Another slide
    h.key_press(Key::End);
    h.run_steps(3);
    assert_eq!((h.state().copies().len(), count(&h, "slide-video")), (0, 0));
}

#[test]
fn the_copies_are_gone_when_the_show_ends_and_when_the_document_is_closed() {
    let mut h = showing(0);
    click(&mut h, "slide-video");
    // It plays, and the show ends
    assert_eq!(h.state().copies().len(), 1);
    h.key_press(Key::Escape);
    h.run_steps(2);
    let slides = |h: &Window| h.state().k.kernel.read().document::<Slides>(h.state().doc).unwrap().clone();
    assert_eq!((h.state().copies().len(), slides(&h).media), (0, None));
    // Again, and closed while it plays
    h.state_mut().start(0);
    h.run_steps(3);
    click(&mut h, "slide-video");
    assert_eq!(h.state().copies().len(), 1);
    let doc = h.state().doc;
    h.state_mut().run(CommandRequest::of::<Close>(doc));
    assert_eq!((h.state().copies().len(), h.state().at()), (0, None));
}

#[test]
fn a_late_click_on_a_player_plays_nothing_and_a_wrong_one_is_refused() {
    let mut h = showing(0);
    let doc = h.state().doc;
    let play = |slide, item| CommandRequest::of::<Play>(PlayParams { doc, slide, item });
    // Drawn for the slide before
    h.state_mut().run(play(2, 0));
    assert_eq!(h.state().k.platform.media.played(), 0);
    // There are only two
    let outcomes = h.state_mut().k.run(play(0, 7)).unwrap();
    assert!(outcomes[0].result.is_err());
    h.state_mut().run(CommandRequest::of::<Stop>(doc));
    h.state_mut().run(play(0, 0));
    assert_eq!(h.state().k.platform.media.played(), 0);
}

#[test]
fn the_notes_are_those_of_the_slide_and_keep_their_room_below_it() {
    let h = window(1.0);
    let (view, doc) = (h.state().k.kernel.read(), h.state().doc);
    assert_eq!(hidden_slides(&view, doc), [false, true, false, false]);
    // Whether the strip is open, and the height that is left for the slide
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    let builder = Harness::builder().with_size(vec2(500.0, 400.0));
    let mut h = builder.with_context_setup(move |ctx| ctx.set_fonts(fonts)).build_ui_state(
        move |ui, (is_open, height): &mut (bool, f32)| {
            let ask = NotesAsk { doc, slide: 2, is_open: *is_open };
            *is_open ^= render_with_notes(ui, LOOK, &view, ask, |ui| *height = ui.available_height());
        },
        (false, 0.0),
    );
    h.run_steps(3);
    // The place of an element, if it is there
    let id = |h: &Harness<'_, (bool, f32)>, id: &str| {
        h.query_all(by().predicate(|node| node.author_id() == Some(id))).map(|node| node.rect()).next()
    };
    let (closed, strip) = (h.state().1, id(&h, "notes-panel").unwrap());
    assert!(
        (MARGIN + closed - strip.top()).abs() < 1.0 && (strip.bottom() + MARGIN - 400.0).abs() < 1.0,
        "{closed} {strip:?}"
    );
    // The heading opens it, and the slide gets smaller
    let head = id(&h, "notes-toggle").unwrap().center();
    h.event(Event::PointerMoved(head));
    for pressed in [true, false] {
        let button = eframe::egui::PointerButton::Primary;
        h.event(Event::PointerButton { pos: head, button, pressed, modifiers: Default::default() });
        h.step();
    }
    h.run_steps(3);
    assert!(h.state().0 && h.state().1 < closed);
    // The third slide has these words
    let body = h.get(by().predicate(|node| node.author_id() == Some("notes-body")));
    assert_eq!(body.accesskit_node().value().or(body.accesskit_node().label()), Some("notes 3".into()));
}
