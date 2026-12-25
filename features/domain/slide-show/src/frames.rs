//! The pictures of a running show: one after the other while something moves, then the finished step.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use vd_contracts::{DocId, EngineDocument, EngineError, OpenDocuments, Origin, Picture};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Pool,
};

use crate::{Show, internal};

/// Frames come no faster than this; a slow one is followed at once.
pub const FRAME_PAUSE: Duration = Duration::from_millis(16);
/// Largest side of a frame in device pixels.
pub const MAX_FRAME_SIDE: f64 = 4096.0;
/// The job and the timer of the next frame.
const KEY: &str = "show.frame";

/// How the frames are drawn.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Drawing {
    /// Device pixels per point; `None` until the UI knows its stage.
    scale: Option<f64>,
    is_busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StageParams {
    pub doc: DocId,
    /// Device pixels per point, so that the slide fits the screen in whole pixels.
    pub scale: f64,
}

/// The UI knows how large the slide is on screen. Sent with the first frame of the show and when the size changes.
pub struct Stage;

impl Command for Stage {
    const ID: &'static str = "show.stage";
    type Params = StageParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, StageParams { doc, scale }: StageParams) -> Result<(), CommandError> {
        if !(scale.is_finite() && scale > 0.0) {
            return Err(EngineError::Validation { field: "scale".into() }.into());
        }
        // Closed or ended meanwhile
        let size = ctx.slice::<OpenDocuments>()?.get(doc).and_then(|document| document.slide_size);
        let (Some(size), true) = (size, ctx.slice::<Show>()?.running.as_ref().is_some_and(|r| r.doc == doc)) else {
            return Ok(());
        };
        let scale = Some(scale.min(MAX_FRAME_SIDE / size.w.max(size.h)));
        if ctx.slice::<Show>()?.drawing.scale == scale {
            return Ok(());
        }
        // The frame on its way has the old size
        stop(ctx)?;
        ctx.slice_mut::<Show>()?.drawing.scale = scale;
        draw(ctx)
    }
}

/// No more frames of this step.
pub(crate) fn stop(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    ctx.cancel_timer(KEY);
    // A cancelled job never answers
    ctx.cancel_job(&JobKey(KEY.into()));
    ctx.slice_mut::<Show>()?.drawing.is_busy = false;
    Ok(())
}

/// Asks for the frame of this moment.
pub(crate) fn draw(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    // Nothing to draw, or nowhere to show it
    let show = ctx.slice::<Show>()?;
    let (Some(running), Some(scale)) = (&show.running, show.drawing.scale) else { return Ok(()) };
    let (number, step_at) = (running.number, running.step_at);
    let document = ctx.slice::<OpenDocuments>()?.get(running.doc).cloned();
    // One at a time, so a slow frame skips ahead instead of queueing
    let Some(document) = document.filter(|_| !show.drawing.is_busy) else { return Ok(()) };
    ctx.slice_mut::<Show>()?.drawing.is_busy = true;
    let run = move |env: &JobEnv<'_>| {
        let mut document = document.handle.lock();
        // Taken after the wait for the handle: the frame is of the moment it is drawn in
        let begin = env.platform.clock.monotonic();
        let elapsed_ms = begin.saturating_sub(step_at).as_secs_f64() * 1000.0;
        let bitmap = match &mut *document {
            EngineDocument::Slides(handle) => handle.show().frame(elapsed_ms, scale, env.cancel).ok(),
            _ => None,
        };
        let took = env.platform.clock.monotonic().saturating_sub(begin);
        CommandRequest::of::<Framed>(FramedParams { number, elapsed_ms, took, picture: bitmap.map(Picture::new) })
    };
    let key = Some(JobKey(KEY.into()));
    ctx.start_job(JobSpec { pool: Pool::Io, key, name: "draw show", run: Box::new(run) });
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct FramedParams {
    number: u64,
    elapsed_ms: f64,
    took: Duration,
    /// `None` when the engine could not draw it: it is left out, and the next one replaces it.
    #[serde(skip)]
    picture: Option<Picture>,
}

/// A frame is there.
struct Framed;

impl Command for Framed {
    const ID: &'static str = "show.framed";
    type Params = FramedParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, params: FramedParams) -> Result<(), CommandError> {
        let show = ctx.slice_mut::<Show>()?;
        show.drawing.is_busy = false;
        // Every step cancels the frames of the one before, so this is of the step on screen
        let Some(running) = show.running.as_mut().filter(|running| running.number == params.number) else {
            return Ok(());
        };
        if let Some(picture) = params.picture {
            running.frame = Some(Arc::new(picture));
        }
        // The transition and the animations. One frame after everything has come to rest is the last
        if params.elapsed_ms < running.step.duration_ms {
            let rest = FRAME_PAUSE.saturating_sub(params.took);
            // A timer without a wait would still cost a frame of the window
            if rest.is_zero() {
                return draw(ctx);
            }
            ctx.schedule(KEY, rest, CommandRequest::of::<Draw>(()));
        }
        Ok(())
    }
}

/// Time for the next frame.
struct Draw;

impl Command for Draw {
    const ID: &'static str = "show.draw";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Timer])
    }

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        draw(ctx)
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    installer.command::<Stage>()?;
    installer.command::<Framed>()?;
    installer.command::<Draw>()
}
