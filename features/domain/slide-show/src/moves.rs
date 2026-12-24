//! Starting, stepping and ending the show.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use vd_contracts::{
    DocId, DocumentClosed, DocumentKind, EngineDocument, EngineError, OpenDocuments, Origin, Picture, ShowStartOptions,
    ShowStep, SlideShow,
};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Effect, InstallError, Installer, JobEnv, JobSpec, Pool,
};
use vd_viewer_model::slide_show::auto_advance_delay_ms;

use crate::{frames, internal, slides};

/// Timer of a slide that moves on by itself.
const ADVANCE: &str = "show.advance";

/// The show on screen.
#[derive(Clone, Debug)]
pub struct Running {
    pub doc: DocId,
    pub step: ShowStep,
    /// When the show and this step began, on `Clock::monotonic`.
    pub started_at: Duration,
    pub step_at: Duration,
    /// The newest frame. The one of the step before stays until this step has one, so the screen never goes black.
    pub frame: Option<Arc<Picture>>,
    pub(crate) use_timings: bool,
    /// Grows with every step, so a frame of another one is known.
    pub(crate) number: u64,
}

/// The slide show; there is one at a time, whatever the number of open documents.
#[derive(Clone, Debug, Default)]
pub struct Show {
    pub running: Option<Running>,
    pub(crate) drawing: frames::Drawing,
    /// Set for good once a player was given a copy.
    pub(crate) has_played: bool,
    /// Clicks that wait for the engine: it takes them one after the other, in order.
    waiting: VecDeque<Move>,
    is_moving: bool,
    /// Grows when a show starts or ends, so an answer about the one before is known.
    session: u64,
}

#[derive(Clone, Debug)]
enum Kind {
    Start(ShowStartOptions, bool),
    Next,
    Previous,
    GoTo(u32),
}

#[derive(Clone, Debug)]
struct Move {
    doc: DocId,
    kind: Kind,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartParams {
    pub doc: DocId,
    #[serde(default)]
    pub options: ShowStartOptions,
    /// `false`: only clicks move the show.
    #[serde(default = "yes")]
    pub use_timings: bool,
}

fn yes() -> bool {
    true
}

/// Starts a show, in place of the one that runs.
pub struct Start;

impl Command for Start {
    const ID: &'static str = "show.start";
    type Params = StartParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, StartParams { doc, options, use_timings }: StartParams) -> Result<(), CommandError> {
        slide_count(ctx, doc)?;
        let show = ctx.slice_mut::<Show>()?;
        // Clicks of the show before mean nothing in this one
        show.session += 1;
        show.waiting.clear();
        add(ctx, Move { doc, kind: Kind::Start(options, use_timings) })
    }
}

/// How many slides a document has; an error for anything but slides.
fn slide_count(ctx: &Ctx<'_>, doc: DocId) -> Result<u32, CommandError> {
    let missing = || EngineError::NotFound { what: "document".into() };
    // Only an open one has slides
    let document = ctx.slice::<OpenDocuments>()?.get(doc).ok_or_else(missing)?;
    if document.kind != DocumentKind::Slides {
        return Err(EngineError::Validation { field: "kind".into() }.into());
    }
    Ok(document.count)
}

/// Whether this document is in a show, or about to be. A click that comes after the end is no error.
fn is_on(show: &Show, doc: DocId) -> bool {
    let runs = show.running.as_ref().is_some_and(|running| running.doc == doc);
    runs || show.waiting.iter().any(|step| step.doc == doc)
}

/// Queues a click for the engine.
fn add(ctx: &mut Ctx<'_>, step: Move) -> Result<(), CommandError> {
    // Whoever clicks does not wait for the slide to move on by itself, nor for a frame of this step
    ctx.cancel_timer(ADVANCE);
    frames::stop(ctx)?;
    ctx.slice_mut::<Show>()?.waiting.push_back(step);
    go_on(ctx)
}

fn step_if_on(ctx: &mut Ctx<'_>, doc: DocId, kind: Kind) -> Result<(), CommandError> {
    // The show ended while the click was on its way
    if !is_on(ctx.slice::<Show>()?, doc) {
        return Ok(());
    }
    add(ctx, Move { doc, kind })
}

/// Hands the next click to the engine, unless it still works on one.
fn go_on(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    let show = ctx.slice::<Show>()?;
    let Some(step) = show.waiting.front().cloned().filter(|_| !show.is_moving) else { return Ok(()) };
    let session = show.session;
    let document = ctx.slice::<OpenDocuments>()?.get(step.doc).cloned();
    let show = ctx.slice_mut::<Show>()?;
    show.waiting.pop_front();
    // Closed: its clicks are taken away by `Closed` as well
    let Some(document) = document else { return Ok(()) };
    show.is_moving = true;
    let run = move |env: &JobEnv<'_>| {
        let result = match &mut *document.handle.lock() {
            EngineDocument::Slides(handle) => make(handle.show(), &step.kind),
            _ => Ok(None),
        };
        // The step begins when the engine has made it
        let at = env.platform.clock.monotonic();
        CommandRequest::of::<Stepped>(SteppedParams { session, done: Some(Done { step, result, at }) })
    };
    // No key: a click must never replace the one before
    ctx.start_job(JobSpec { pool: Pool::Io, key: None, name: "step show", run: Box::new(run) });
    Ok(())
}

fn make(show: &mut dyn SlideShow, kind: &Kind) -> Result<Option<ShowStep>, EngineError> {
    match kind {
        Kind::Start(options, _) => show.start(options).map(Some),
        // Nothing after the last step: the show is over
        Kind::Next => Ok(show.next()),
        Kind::Previous => Ok(show.previous()),
        Kind::GoTo(slide) => show.goto(*slide).map(Some),
    }
}

struct Done {
    step: Move,
    result: Result<Option<ShowStep>, EngineError>,
    at: Duration,
}

#[derive(Serialize, Deserialize)]
struct SteppedParams {
    session: u64,
    #[serde(skip)]
    done: Option<Done>,
}

/// The engine made a step.
struct Stepped;

impl Command for Stepped {
    const ID: &'static str = "show.stepped";
    type Params = SteppedParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, SteppedParams { session, done }: SteppedParams) -> Result<(), CommandError> {
        let show = ctx.slice_mut::<Show>()?;
        show.is_moving = false;
        // Of a show that ended or was started anew
        if let Some(done) = done.filter(|_| show.session == session) {
            arrive(ctx, done)?;
        }
        go_on(ctx)?;
        // With another click on its way nobody would see the frame
        if ctx.slice::<Show>()?.is_moving { Ok(()) } else { frames::draw(ctx) }
    }
}

/// Puts a step on screen, or ends the show after the last one.
fn arrive(ctx: &mut Ctx<'_>, Done { step: Move { doc, kind }, result, at }: Done) -> Result<(), CommandError> {
    let step = match result {
        Ok(Some(step)) => step,
        Ok(None) => return end(ctx),
        // It never began. A jump that failed changes nothing.
        Err(_) if matches!(kind, Kind::Start(..)) => return end(ctx),
        Err(_) => return Ok(()),
    };
    let delay = {
        let show = ctx.slice_mut::<Show>()?;
        let before = show.running.take();
        // The same show goes on, unless this is a new one
        let number = before.as_ref().map_or(0, |running| running.number) + 1;
        let (started_at, use_timings) = match (&kind, &before) {
            (Kind::Start(_, use_timings), _) => (at, *use_timings),
            (_, Some(running)) => (running.started_at, running.use_timings),
            // Not reached: a click is only taken for a show that is on
            (_, None) => (at, true),
        };
        let frame = before.filter(|running| running.doc == doc).and_then(|running| running.frame);
        let delay = auto_advance_delay_ms(&step, use_timings);
        show.running = Some(Running { doc, step, started_at, step_at: at, frame, use_timings, number });
        delay
    };
    if matches!(kind, Kind::Start(..)) {
        ctx.effect(Effect::FullScreen(true));
    }
    if let Some(delay) = delay {
        // Not a number or below zero is "at once", as a browser's timer takes it
        let delay = Duration::try_from_secs_f64(delay.max(0.0) / 1000.0).unwrap_or(Duration::MAX);
        ctx.schedule(ADVANCE, delay, CommandRequest::of::<Next>(doc));
    }
    Ok(())
}

/// Ends the show, whether it is on screen or only about to be.
fn end(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    ctx.cancel_timer(ADVANCE);
    // Nothing of it may still arrive
    frames::stop(ctx)?;
    let show = ctx.slice_mut::<Show>()?;
    show.session += 1;
    show.waiting.clear();
    // The window is only given back when the show had taken it
    if let Some(running) = show.running.take() {
        ctx.effect(Effect::FullScreen(false));
        slides::drop_media(ctx, running.doc)?;
    }
    Ok(())
}

/// The next click or slide; after the last one the show ends.
pub struct Next;

impl Command for Next {
    const ID: &'static str = "show.next";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        step_if_on(ctx, doc, Kind::Next)
    }
}

/// The click or slide before.
pub struct Previous;

impl Command for Previous {
    const ID: &'static str = "show.previous";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        step_if_on(ctx, doc, Kind::Previous)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoToParams {
    pub doc: DocId,
    pub slide: u32,
}

/// Jumps to a slide.
pub struct GoTo;

impl Command for GoTo {
    const ID: &'static str = "show.goTo";
    type Params = GoToParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, GoToParams { doc, slide }: GoToParams) -> Result<(), CommandError> {
        // Refused here, so that the engine never sees it
        if slide >= slide_count(ctx, doc)? {
            return Err(EngineError::Validation { field: "index".into() }.into());
        }
        step_if_on(ctx, doc, Kind::GoTo(slide))
    }
}

/// Ends the show of a document (Esc).
pub struct Stop;

impl Command for Stop {
    const ID: &'static str = "show.stop";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        let show = ctx.slice::<Show>()?;
        // The start itself may still be with the engine, and then nothing is on screen or waiting
        if is_on(show, doc) || (show.is_moving && show.running.is_none()) { end(ctx) } else { Ok(()) }
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    // What the UI sends
    installer.slice(Show::default())?;
    installer.command::<Start>()?;
    installer.command::<Next>()?;
    installer.command::<Previous>()?;
    installer.command::<GoTo>()?;
    installer.command::<Stop>()?;
    // Its own; a closed document has no show
    installer.command::<Stepped>()?;
    installer.on(|_view, event: &DocumentClosed, out| out.push(CommandRequest::of::<Stop>(event.0)));
    Ok(())
}
