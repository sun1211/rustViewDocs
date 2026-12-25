//! `slide-show` with the real kernel and `documents`: steps, timings, frames, and what each slide has.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use vd_contracts::{
    CancelToken, CivilDateTime, DocId, DocumentEngine, EngineCapabilities, EngineDocument, EngineError,
    EngineOpenRequest, KindCapabilities, MediaItem, MediaKind, OpenDocuments, OpenLimits, Origin, RectPt,
    ShowStartOptions, ShowStep,
};
use vd_feature_documents::{Close, DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::InteractionFeature;
use vd_feature_notifications::NotificationsFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_settings::SettingsFeature;
use vd_feature_slide_show::{
    GoTo, GoToParams, MAX_FRAME_SIDE, Media, MediaParams, Next, Presenter, Previous, Running, Show, SlideShowFeature,
    Slides, Stage, StageParams, Start, StartParams, Stop, presenter,
};
use vd_feature_view::ViewFeature;
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::{CommandError, CommandRequest};
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{FakePaged, FakeSlides};
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};

fn limits() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

struct App {
    k: TestKernel,
    doc: DocId,
}

impl App {
    /// The app with one open file that the engine reads as `open` says.
    fn with(open: impl Fn() -> EngineDocument + Send + Sync + 'static) -> Self {
        let platform = FakePlatform::default();
        // A valid package; the engine decides what is in it
        let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
        platform.files.add("/a.docx", "a.docx", &file);
        let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
        let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
        let engine = FakeEngine::default().with_capabilities(capabilities).with_open(move |_, _| Ok(open()));
        let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
        // The features an open needs and the one under test
        let builder = builder.feature(DocumentsFeature::new(limits())).feature(InteractionFeature);
        let builder = builder.feature(SettingsFeature).feature(RecentsFeature).feature(ViewFeature);
        let builder = builder.feature(NotificationsFeature).feature(SlideShowFeature);
        let mut app = Self { k: builder.build().unwrap(), doc: DocId(0) };
        app.open();
        app
    }

    /// Opens the file, a second time in a second tab after a close.
    fn open(&mut self) {
        self.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
        self.doc = self.k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    }

    fn close(&mut self) {
        self.run(CommandRequest::of::<Close>(self.doc)).unwrap();
    }

    fn run(&mut self, request: CommandRequest) -> Result<Value, CommandError> {
        let outcomes = self.k.run(request).unwrap();
        // Nothing that it caused may go wrong unseen
        for outcome in &outcomes[1..] {
            assert!(outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
        }
        outcomes[0].result.clone()
    }

    fn start(&mut self, options: ShowStartOptions, use_timings: bool) {
        let params = StartParams { doc: self.doc, options, use_timings };
        self.run(CommandRequest::of::<Start>(params)).unwrap();
    }

    fn next(&mut self) {
        self.run(CommandRequest::of::<Next>(self.doc)).unwrap();
    }

    fn previous(&mut self) {
        self.run(CommandRequest::of::<Previous>(self.doc)).unwrap();
    }

    fn go_to(&mut self, slide: u32) -> Result<Value, CommandError> {
        self.run(CommandRequest::of::<GoTo>(GoToParams { doc: self.doc, slide }))
    }

    fn stop(&mut self) {
        self.run(CommandRequest::of::<Stop>(self.doc)).unwrap();
    }

    fn stage(&mut self, scale: f64) -> Result<Value, CommandError> {
        self.run(CommandRequest::of::<Stage>(StageParams { doc: self.doc, scale }))
    }

    fn running(&self) -> Option<Running> {
        self.k.kernel.read().slice::<Show>().unwrap().running.clone()
    }

    fn step(&self) -> Option<ShowStep> {
        self.running().map(|running| running.step)
    }

    /// Slide and click on screen.
    fn at(&self) -> Option<(u32, u32)> {
        self.step().map(|step| (step.slide, step.click))
    }

    /// Width of the frame on screen.
    fn frame(&self) -> Option<u32> {
        self.running().and_then(|running| running.frame).map(|frame| frame.width)
    }

    fn slides(&self) -> Slides {
        self.k.kernel.read().document::<Slides>(self.doc).unwrap().clone()
    }

    fn advance(&mut self, millis: u64) {
        self.k.advance(Duration::from_millis(millis)).unwrap();
    }
}

/// A file of the corpus, read by the real engine.
fn real(path: &str) -> impl Fn() -> EngineDocument + Send + Sync + 'static {
    let bytes = std::fs::read(vd_test_support::fixtures().join("corpus").join(path)).unwrap();
    let name = path.rsplit('/').next().unwrap().to_owned();
    move || {
        // Any day will do
        let today = CivilDateTime { year: 2026, month: 1, day: 2, hour: 3, minute: 4, second: 5 };
        let (name, bytes) = (name.clone(), bytes.as_slice().into());
        // A desktop app with its usual limits
        let request = EngineOpenRequest { name, bytes, password: None, limits: limits(), today };
        vd_engine::RustEngine::new().open(request, &CancelToken::default()).unwrap()
    }
}

/// Some slides without clicks.
fn plain(count: u32) -> impl Fn() -> EngineDocument + Send + Sync + 'static {
    move || FakeSlides::new(count, &[], &[]).open()
}

// Ported: $SRC packages/core/test/services/other-services.test.ts "[F-SLIDES-10] slide show: hidden slides, clicks, auto-advance timers, presenter data"
#[test]
fn a_show_takes_clicks_and_skips_hidden_slides() {
    // The second slide is hidden; the first has one click
    let mut app = App::with(|| FakeSlides::new(4, &[1], &[(0, 1)]).open());
    app.start(ShowStartOptions::default(), true);
    assert_eq!((app.at(), app.step().unwrap().clicks), (Some((0, 0)), 1));
    app.next();
    assert_eq!(app.at(), Some((0, 1)));
    app.next();
    assert_eq!(app.at(), Some((2, 0)));
    let infos = app.slides().infos;
    assert_eq!(presenter(&infos, 2), Presenter { notes: Some("notes 3"), next_slide: Some(3) });
    // The presenter is told of no hidden slide either, and the last one has none after it
    assert_eq!((presenter(&infos, 0).next_slide, presenter(&infos, 3).next_slide), (Some(2), None));
    // Past the end the show stops, and no timer is left
    app.next();
    app.next();
    assert_eq!(app.at(), None);
    assert!(app.k.advance(Duration::from_secs(3600)).unwrap().is_empty());
}

// Ported: $SRC packages/core/test/services/viewer-service.test.ts "[F-VIEWER-07] runs a slide show and exposes its step in the snapshot"
#[test]
fn a_show_says_its_step_until_it_is_stopped() {
    let mut app = App::with(plain(3));
    assert_eq!(app.slides().infos[0].title.as_deref(), Some("Slide 1"));
    app.start(ShowStartOptions::default(), true);
    assert_eq!((app.running().unwrap().doc, app.at()), (app.doc, Some((0, 0))));
    // It covers the screen as long as it runs
    assert_eq!(app.k.full_screen, Some(true));
    app.next();
    assert_eq!(app.at(), Some((1, 0)));
    app.stage(1.0).unwrap();
    assert_eq!(app.frame(), Some(720));
    assert_eq!(presenter(&app.slides().infos, 1).notes, Some("notes 2"));
    // A jump outside the deck is refused and changes nothing
    let refused = app.go_to(99).unwrap_err();
    assert!(format!("{refused:?}").contains("validation"), "{refused:?}");
    assert!(app.go_to(3).is_err());
    assert_eq!(app.at(), Some((1, 0)));
    // Esc gives the screen back
    app.stop();
    assert_eq!((app.at(), app.k.full_screen), (None, Some(false)));
}

#[test]
fn real_decks_give_the_steps_and_slides_of_the_oracle() {
    use vd_test_support::oracle::{Oracle, differences};
    let files = vd_test_support::corpus::manifest().unwrap();
    let decks: Vec<_> = files.iter().filter(|f| f.path.ends_with(".pptx") && Oracle::of(f).has("show.json")).collect();
    // Decks with hidden slides, clicks and timings are among them
    assert!(decks.len() > 20, "{}", decks.len());
    for file in decks {
        let want = Oracle::of(file).json("show.json").unwrap();
        let mut app = App::with(real(&file.path));
        // By clicks alone, as the export went
        app.start(ShowStartOptions::default(), false);
        let expected = want["steps"].as_array().unwrap();
        for (at, step) in expected.iter().enumerate() {
            let got = json!(app.step());
            assert_eq!(differences(step, &got), Vec::<String>::new(), "{} step {at}", file.path);
            app.next();
        }
        // The export looked at the first slides only
        let slides = want["slides"].as_array().unwrap();
        let infos: Vec<Value> = app.slides().infos.iter().take(slides.len()).map(|info| json!(info)).collect();
        assert_eq!(differences(&want["slides"], &json!(infos)), Vec::<String>::new(), "{}", file.path);
    }
}

#[test]
fn a_show_can_begin_anywhere_and_go_back() {
    let mut app = App::with(|| FakeSlides::new(4, &[1], &[(0, 2)]).open());
    app.start(ShowStartOptions { from_slide: Some(2), ..ShowStartOptions::default() }, true);
    assert_eq!(app.at(), Some((2, 0)));
    // To the last click of the slide before
    app.previous();
    assert_eq!(app.at(), Some((0, 2)));
    app.go_to(3).unwrap();
    assert_eq!(app.at(), Some((3, 0)));
    // Started again with other options, while it runs
    app.start(ShowStartOptions { from_slide: Some(1), show_hidden: true, ..ShowStartOptions::default() }, true);
    assert_eq!(app.at(), Some((1, 0)));
}

#[test]
fn a_slide_with_timings_moves_on_by_itself() {
    // The first slide after 2 s, but never before its animation of 3 s is over; the second waits for a click
    let deck = || FakeSlides::new(3, &[], &[]).timed(0, 3000.0, Some(2000.0)).timed(2, 0.0, Some(500.0)).open();
    let mut app = App::with(deck);
    app.start(ShowStartOptions::default(), true);
    app.advance(2999);
    assert_eq!(app.at(), Some((0, 0)));
    app.advance(1);
    assert_eq!(app.at(), Some((1, 0)));
    app.advance(3_600_000);
    assert_eq!(app.at(), Some((1, 0)));
    // The last slide ends the show
    app.next();
    app.advance(499);
    assert_eq!(app.at(), Some((2, 0)));
    app.advance(1);
    assert_eq!((app.at(), app.k.full_screen), (None, Some(false)));
    // A click takes the place of the timer
    app.start(ShowStartOptions::default(), true);
    app.advance(1000);
    app.next();
    app.advance(60_000);
    assert_eq!(app.at(), Some((1, 0)));
    // Without timings only clicks count
    app.start(ShowStartOptions::default(), false);
    app.advance(60_000);
    assert_eq!(app.at(), Some((0, 0)));
    app.go_to(2).unwrap();
    app.advance(60_000);
    assert_eq!(app.at(), Some((2, 0)));
}

#[test]
fn a_file_cannot_break_the_timer() {
    for auto in [f64::NAN, -5.0, f64::INFINITY] {
        let mut app = App::with(move || FakeSlides::new(2, &[], &[]).timed(0, 0.0, Some(auto)).open());
        app.start(ShowStartOptions::default(), true);
        // Not a number is at once, endless is never
        app.advance(1);
        assert_eq!(app.at(), Some((u32::from(auto.is_nan() || auto < 0.0), 0)), "{auto}");
    }
}

#[test]
fn quick_clicks_all_count_and_in_order() {
    let (hold, begun) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicU32::new(0)));
    let (gate, count) = (hold.clone(), begun.clone());
    // The engine is slow with every click
    let mut app = App::with(move || {
        let (gate, count) = (gate.clone(), count.clone());
        let slow = move || {
            count.fetch_add(1, Ordering::SeqCst);
            while gate.load(Ordering::SeqCst) {
                std::thread::yield_now();
            }
        };
        FakeSlides::new(9, &[], &[]).on_next(slow).open()
    });
    app.start(ShowStartOptions::default(), true);
    // Sent without waiting for an answer
    let click =
        |app: &mut App, request: CommandRequest| app.k.kernel.dispatch(request, Origin::Ui).map(|_| ()).unwrap();
    // Three on, one back, one on
    let doc = app.doc;
    for _ in 0..3 {
        click(&mut app, CommandRequest::of::<Next>(doc));
    }
    click(&mut app, CommandRequest::of::<Previous>(doc));
    click(&mut app, CommandRequest::of::<Next>(doc));
    hold.store(false, Ordering::SeqCst);
    app.k.settle().unwrap();
    // Four steps of the engine: the move back takes none
    assert_eq!((app.at(), begun.load(Ordering::SeqCst)), (Some((3, 0)), 4));
    // Esc with two clicks still on their way: the show stays closed
    hold.store(true, Ordering::SeqCst);
    click(&mut app, CommandRequest::of::<Next>(doc));
    click(&mut app, CommandRequest::of::<Next>(doc));
    click(&mut app, CommandRequest::of::<Stop>(doc));
    hold.store(false, Ordering::SeqCst);
    app.k.settle().unwrap();
    assert_eq!(app.at(), None);
    app.start(ShowStartOptions::default(), true);
    hold.store(true, Ordering::SeqCst);
    click(&mut app, CommandRequest::of::<Next>(doc));
    click(&mut app, CommandRequest::of::<Next>(doc));
    click(&mut app, CommandRequest::of::<Stop>(doc));
    assert_eq!(app.at(), None);
    // And the one that starts right after it begins at its own first slide
    click(
        &mut app,
        CommandRequest::of::<Start>(StartParams { doc, options: ShowStartOptions::default(), use_timings: true }),
    );
    hold.store(false, Ordering::SeqCst);
    app.k.settle().unwrap();
    assert_eq!(app.at(), Some((0, 0)));
}

#[test]
fn many_quick_moves_end_where_they_would_one_by_one() {
    let mut app = App::with(plain(9));
    app.start(ShowStartOptions::default(), true);
    // Two at a time with the engine would swap places sooner or later
    for _ in 0..40 {
        let moves = [
            CommandRequest::of::<GoTo>(GoToParams { doc: app.doc, slide: 6 }),
            CommandRequest::of::<Next>(app.doc),
            CommandRequest::of::<GoTo>(GoToParams { doc: app.doc, slide: 2 }),
            CommandRequest::of::<Next>(app.doc),
        ];
        for request in moves {
            app.k.kernel.inbox().post(request, Origin::Ui);
        }
        app.k.settle().unwrap();
        // One on from the slide of the second jump
        assert_eq!(app.at(), Some((3, 0)));
    }
}

#[test]
fn the_show_remembers_when_it_and_its_step_began() {
    let mut app = App::with(plain(3));
    app.start(ShowStartOptions::default(), true);
    let begin = app.running().unwrap();
    // The first slide stays for five seconds
    app.advance(5000);
    app.next();
    let now = app.running().unwrap();
    // For the presenter's clock, and for the frames
    assert_eq!((now.started_at, now.step_at), (begin.started_at, begin.step_at + Duration::from_secs(5)));
}

#[test]
fn a_slow_engine_gets_no_pause_and_a_click_no_old_frame() {
    let clock: Arc<Mutex<Option<Arc<vd_platform::fake::FakeClock>>>> = Arc::default();
    let (slow, times) = (clock.clone(), Arc::new(Mutex::new(Vec::new())));
    let (seen, hold) = (times.clone(), Arc::new(AtomicBool::new(false)));
    let gate = hold.clone();
    let mut app = App::with(move || {
        let (slow, seen, gate) = (slow.clone(), seen.clone(), gate.clone());
        let frame = move |time| {
            seen.lock().unwrap().push(time);
            // Each frame takes 30 ms
            if let Some(clock) = &*slow.lock().unwrap() {
                clock.advance(Duration::from_millis(30));
            }
            while gate.load(Ordering::SeqCst) {
                std::thread::yield_now();
            }
            Ok(())
        };
        FakeSlides::new(3, &[], &[]).timed(0, 100.0, None).timed(1, 100.0, None).on_frame(frame).open()
    });
    app.start(ShowStartOptions::default(), true);
    *clock.lock().unwrap() = Some(app.k.platform.clock.clone());
    // One follows the other without the clock being moved by anybody else
    app.stage(1.0).unwrap();
    assert_eq!(*times.lock().unwrap(), [0.0, 30.0, 60.0, 90.0, 120.0]);
    // A click while a frame is drawn: that frame is given up, and those of the next slide come
    hold.store(true, Ordering::SeqCst);
    app.k.kernel.dispatch(CommandRequest::of::<Stage>(StageParams { doc: app.doc, scale: 2.0 }), Origin::Ui).unwrap();
    // The sixth frame is held by the engine now
    while times.lock().unwrap().len() < 6 {
        std::thread::yield_now();
    }
    app.k.kernel.dispatch(CommandRequest::of::<Next>(app.doc), Origin::Ui).unwrap();
    hold.store(false, Ordering::SeqCst);
    app.k.settle().unwrap();
    assert_eq!((app.at(), app.frame()), (Some((1, 0)), Some(1440)));
    assert_eq!(times.lock().unwrap()[6..], [0.0, 30.0, 60.0, 90.0, 120.0]);
}

#[test]
fn a_late_frame_is_followed_at_once_without_a_timer() {
    let clock: Arc<Mutex<Option<Arc<vd_platform::fake::FakeClock>>>> = Arc::default();
    let (slow, drawn) = (clock.clone(), Arc::new(AtomicU32::new(0)));
    let (seen, held) = (drawn.clone(), Arc::new(AtomicBool::new(true)));
    let gate = held.clone();
    let mut app = App::with(move || {
        let (slow, seen, gate) = (slow.clone(), seen.clone(), gate.clone());
        let frame = move |_| {
            // The first takes longer than the pause between two; the second waits, so that nothing hides what led to it
            if let Some(clock) = &*slow.lock().unwrap() {
                clock.advance(Duration::from_millis(30));
            }
            if seen.fetch_add(1, Ordering::SeqCst) == 1 {
                while gate.load(Ordering::SeqCst) {
                    std::thread::yield_now();
                }
            }
            Ok(())
        };
        FakeSlides::new(1, &[], &[]).timed(0, 100.0, None).on_frame(frame).open()
    });
    app.start(ShowStartOptions::default(), true);
    *clock.lock().unwrap() = Some(app.k.platform.clock.clone());
    // Pumped by hand, because the helper would not show what is between two frames
    app.k.kernel.dispatch(CommandRequest::of::<Stage>(StageParams { doc: app.doc, scale: 1.0 }), Origin::Ui).unwrap();
    // A timer would make the window draw a picture of its own before the next frame is even begun
    while drawn.load(Ordering::SeqCst) < 2 {
        app.k.kernel.pump();
        let timer = app.k.kernel.next_timer();
        // Lets go of the engine before the test fails, or it would never end
        if timer.is_some() {
            held.store(false, Ordering::SeqCst);
        }
        assert_eq!(timer, None);
    }
    held.store(false, Ordering::SeqCst);
    app.k.settle().unwrap();
}

#[test]
fn a_show_that_is_stopped_before_it_began_never_begins() {
    let mut app = App::with(plain(3));
    let start = StartParams { doc: app.doc, options: ShowStartOptions::default(), use_timings: true };
    app.k.kernel.dispatch(CommandRequest::of::<Start>(start), Origin::Ui).unwrap();
    app.k.kernel.dispatch(CommandRequest::of::<Stop>(app.doc), Origin::Ui).unwrap();
    app.k.settle().unwrap();
    // The window was never taken, so it is not given back
    assert_eq!((app.at(), app.k.full_screen), (None, None));
    // Clicks without a show are no mistake
    app.next();
    app.previous();
    app.go_to(1).unwrap();
    app.stop();
    app.stage(1.0).unwrap();
    assert_eq!((app.at(), app.k.full_screen), (None, None));
}

#[test]
fn closing_the_document_ends_its_show() {
    let mut app = App::with(|| FakeSlides::new(3, &[], &[]).timed(0, 0.0, Some(1000.0)).open());
    let first = app.doc;
    app.open();
    app.start(ShowStartOptions::default(), true);
    // Another document: nothing to do with the show
    app.run(CommandRequest::of::<Close>(first)).unwrap();
    assert_eq!(app.at(), Some((0, 0)));
    app.close();
    assert_eq!((app.at(), app.k.full_screen), (None, Some(false)));
    // Nor does the timer of the slide go off
    assert!(app.k.advance(Duration::from_secs(10)).unwrap().is_empty());
}

#[test]
fn frames_come_while_something_moves_and_once_after() {
    let times = Arc::new(Mutex::new(Vec::new()));
    let seen = times.clone();
    let deck = move || {
        let seen = seen.clone();
        // 40 ms of animation, on the first slide only
        let slides = FakeSlides::new(3, &[], &[]).timed(0, 40.0, None);
        slides
            .on_frame(move |time| {
                seen.lock().unwrap().push(time);
                Ok(())
            })
            .open()
    };
    let mut app = App::with(deck);
    let taken = || std::mem::take(&mut *times.lock().unwrap());
    app.start(ShowStartOptions::default(), true);
    // The UI has not said how large the slide is
    assert_eq!((app.frame(), taken()), (None, vec![]));
    app.stage(1.0).unwrap();
    assert_eq!(app.frame(), Some(720));
    // One after the other, no closer than a screen can show
    app.advance(15);
    app.advance(1);
    app.advance(16);
    app.advance(16);
    assert_eq!(taken(), [0.0, 16.0, 32.0, 48.0]);
    // At rest: nothing is drawn any more
    app.advance(1000);
    assert_eq!(taken(), Vec::<f64>::new());
    // The next step begins at its own zero, and keeps the size
    app.next();
    assert_eq!((app.frame(), taken()), (Some(720), vec![0.0]));
    // The same size again asks for nothing; another one for the picture as it is now
    app.advance(100);
    app.stage(1.0).unwrap();
    assert_eq!(taken(), Vec::<f64>::new());
    app.stage(2.0).unwrap();
    assert_eq!((app.frame(), taken()), (Some(1440), vec![100.0]));
}

#[test]
fn a_transition_moves_too() {
    // The second slide of a real deck comes in within a second; the frames of its first and last moment differ
    let mut app = App::with(real("slides/a-1742f8e5.pptx"));
    app.start(ShowStartOptions::default(), false);
    let pixels = |app: &App| {
        let frame = app.running().unwrap().frame.unwrap();
        let mut rgba = None;
        // The pixels leave the picture when they are taken
        frame.show(|bitmap| {
            rgba = Some(bitmap.rgba);
            Some(())
        });
        rgba.unwrap()
    };
    app.go_to(1).unwrap();
    app.stage(0.25).unwrap();
    let first = pixels(&app);
    // Long after the end
    app.advance(5000);
    let last = pixels(&app);
    assert_eq!(first.len(), last.len());
    assert!(first != last, "{:?}", app.step());
}

#[test]
fn a_frame_stays_until_the_next_step_has_one() {
    let fails = Arc::new(AtomicBool::new(false));
    let broken = fails.clone();
    let mut app = App::with(move || {
        let broken = broken.clone();
        let draw = move |_| match broken.load(Ordering::SeqCst) {
            true => Err(EngineError::NotFound { what: "slide".into() }),
            false => Ok(()),
        };
        FakeSlides::new(3, &[], &[]).timed(1, 40.0, None).on_frame(draw).open()
    });
    app.start(ShowStartOptions::default(), true);
    app.stage(1.0).unwrap();
    // The engine cannot draw the second slide at first
    fails.store(true, Ordering::SeqCst);
    // What the audience sees now
    let before = app.running().unwrap().frame.unwrap();
    app.next();
    let now = app.running().unwrap();
    assert!(now.step.slide == 1 && Arc::ptr_eq(&before, &now.frame.unwrap()));
    // The one after it is drawn again
    fails.store(false, Ordering::SeqCst);
    app.advance(16);
    assert!(!Arc::ptr_eq(&before, &app.running().unwrap().frame.unwrap()));
}

#[test]
fn a_stage_without_a_size_is_refused_and_a_huge_one_is_bounded() {
    let mut app = App::with(plain(2));
    app.start(ShowStartOptions::default(), true);
    for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        // Not through JSON, which has no such numbers
        assert!(app.stage(scale).is_err(), "{scale}");
    }
    // A screen of a million points does not exist
    app.stage(1000.0).unwrap();
    assert_eq!(app.frame(), Some(MAX_FRAME_SIDE as u32));
}

#[test]
fn audio_and_video_come_for_the_slide_on_screen() {
    let item = || MediaItem {
        id: "m1".into(),
        kind: MediaKind::Video,
        mime: "video/mp4".into(),
        rect: RectPt { x: 1.0, y: 2.0, w: 3.0, h: 4.0 },
        bytes: vec![1, 2, 3].into(),
    };
    let mut app = App::with(move || {
        let mut slides = FakeSlides::new(3, &[], &[]);
        slides.media = vec![item()];
        slides.open()
    });
    // Only on demand
    assert_eq!(app.slides().media, None);
    let ask = |app: &App, slide: u32| CommandRequest::of::<Media>(MediaParams { doc: app.doc, slide });
    let request = ask(&app, 0);
    app.run(request).unwrap();
    let media = app.slides().media.unwrap();
    assert_eq!((media.slide, media.items.as_slice()), (0, &[item()][..]));
    // Asked again: the same bytes, not read a second time
    let request = ask(&app, 0);
    app.run(request).unwrap();
    assert!(Arc::ptr_eq(&media.items, &app.slides().media.unwrap().items));
    // Another slide: its players are gone before the answer is there
    app.k.kernel.dispatch(ask(&app, 1), Origin::Ui).unwrap();
    assert_eq!(app.slides().media, None);
    app.k.settle().unwrap();
    // That slide has none
    let media = app.slides().media.unwrap();
    assert_eq!((media.slide, media.items.len()), (1, 0));
}

#[test]
fn other_documents_have_no_show_and_no_slides() {
    let mut app = App::with(|| FakePaged::word(2).open());
    let start = StartParams { doc: app.doc, options: ShowStartOptions::default(), use_timings: true };
    // Pages cannot be shown as a show
    assert!(app.run(CommandRequest::of::<Start>(start)).is_err());
    assert!(app.go_to(0).is_err());
    assert_eq!((app.at(), app.slides()), (None, Slides::default()));
    // Nor has one that is closed
    app.close();
    assert!(app.go_to(0).is_err());
}

#[test]
fn its_own_steps_are_closed_to_the_ui() {
    let mut app = App::with(plain(2));
    let doc = app.doc;
    // As the job would send it
    let frame = json!({ "number": 1, "elapsed_ms": 0.0, "took": { "secs": 0, "nanos": 0 } });
    let steps = [
        ("show.stepped", json!({ "session": 0 })),
        ("show.framed", frame),
        ("show.draw", json!(null)),
        ("show.infos", json!(doc)),
        ("show.infosRead", json!({ "doc": doc })),
        ("show.mediaRead", json!({ "doc": doc, "slide": 0 })),
    ];
    // None may succeed, and nothing may have changed
    for (id, params) in steps {
        assert!(app.run(CommandRequest::named(id, params)).is_err(), "{id}");
    }
    assert_eq!(app.slides().infos.len(), 2);
}
