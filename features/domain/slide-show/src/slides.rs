//! What is known of each slide, and its audio and video.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vd_contracts::{
    DocId, DocumentKind, DocumentOpened, EngineDocument, EngineError, MediaItem, OpenDocuments, Origin, SharedHandle,
    SlideInfo,
};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Effect, InstallError, Installer, JobEnv, JobKey, JobSpec,
    MediaCopy, Pool,
};

use crate::{Show, internal};

/// The audio and video of one slide. Their bytes stay in the app.
#[derive(Clone, Debug, PartialEq)]
pub struct SlideMedia {
    pub slide: u32,
    pub items: Arc<Vec<MediaItem>>,
}

/// The slides of one document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slides {
    /// Titles, notes, comments and hidden slides; empty until they were read.
    pub infos: Arc<Vec<SlideInfo>>,
    /// Of the slide that was asked for last; `None` until it was read.
    pub media: Option<SlideMedia>,
}

/// What a presenter sees besides the slide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presenter<'a> {
    pub notes: Option<&'a str>,
    /// The next slide that is not hidden.
    pub next_slide: Option<u32>,
}

#[must_use]
pub fn presenter(infos: &[SlideInfo], slide: u32) -> Presenter<'_> {
    let notes = infos.get(slide as usize).and_then(|info| info.notes.as_deref());
    // Hidden slides are skipped, as the show does
    let next_slide = (0..).zip(infos).find(|(index, info)| *index > slide && !info.hidden).map(|(index, _)| index);
    Presenter { notes, next_slide }
}

fn handle(ctx: &Ctx<'_>, doc: DocId) -> Result<SharedHandle, CommandError> {
    let missing = || EngineError::NotFound { what: "document".into() };
    Ok(ctx.slice::<OpenDocuments>()?.get(doc).ok_or_else(missing)?.handle.clone())
}

/// Reads what is known of every slide. Runs by itself when a presentation opens.
struct Infos;

impl Command for Infos {
    const ID: &'static str = "show.infos";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        let handle = handle(ctx, doc)?;
        let run = move |_: &JobEnv<'_>| {
            let infos = match &*handle.lock() {
                // A slide that cannot be described leaves all of them out, as in v1.0
                EngineDocument::Slides(slides) => (0..slides.slide_count()).map(|i| slides.slide_info(i)).collect(),
                _ => Ok(Vec::new()),
            };
            let infos = infos.unwrap_or_default();
            CommandRequest::of::<InfosRead>(InfosParams { doc, infos })
        };
        // No key: it runs once for each document
        ctx.start_job(JobSpec { pool: Pool::Io, key: None, name: "read slides", run: Box::new(run) });
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct InfosParams {
    doc: DocId,
    #[serde(skip)]
    infos: Vec<SlideInfo>,
}

struct InfosRead;

impl Command for InfosRead {
    const ID: &'static str = "show.infosRead";
    type Params = InfosParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, InfosParams { doc, infos }: InfosParams) -> Result<(), CommandError> {
        // Closed while they were read
        if let Ok(slides) = ctx.document_mut::<Slides>(doc) {
            slides.infos = Arc::new(infos);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaParams {
    pub doc: DocId,
    pub slide: u32,
}

/// Reads the audio and video of the slide on screen.
pub struct Media;

impl Command for Media {
    const ID: &'static str = "show.media";
    type Params = MediaParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, MediaParams { doc, slide }: MediaParams) -> Result<(), CommandError> {
        let handle = handle(ctx, doc)?;
        // Asked again for the same slide
        if ctx.document_mut::<Slides>(doc)?.media.as_ref().is_some_and(|media| media.slide == slide) {
            return Ok(());
        }
        // The players of the slide before go at once, and its bytes with them
        drop_media(ctx, doc)?;
        let run = move |_: &JobEnv<'_>| {
            let items = match &*handle.lock() {
                EngineDocument::Slides(slides) => slides.media(slide),
                _ => Vec::new(),
            };
            CommandRequest::of::<MediaRead>(MediaReadParams { doc, slide, items })
        };
        // The slide on screen now wins
        let key = Some(JobKey(format!("show.media/{}", doc.0)));
        ctx.start_job(JobSpec { pool: Pool::Io, key, name: "read media", run: Box::new(run) });
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct MediaReadParams {
    doc: DocId,
    slide: u32,
    #[serde(skip)]
    items: Vec<MediaItem>,
}

struct MediaRead;

impl Command for MediaRead {
    const ID: &'static str = "show.mediaRead";
    type Params = MediaReadParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, MediaReadParams { doc, slide, items }: MediaReadParams) -> Result<(), CommandError> {
        // Closed while they were read
        if let Ok(slides) = ctx.document_mut::<Slides>(doc) {
            slides.media = Some(SlideMedia { slide, items: Arc::new(items) });
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayParams {
    pub doc: DocId,
    pub slide: u32,
    /// The place in the media of the slide.
    pub item: usize,
}

/// Plays audio or video of the slide on screen in the player of the system (README D9).
pub struct Play;

impl Command for Play {
    const ID: &'static str = "show.play";
    type Params = PlayParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, PlayParams { doc, slide, item }: PlayParams) -> Result<(), CommandError> {
        let media = ctx.document_mut::<Slides>(doc)?.media.clone();
        // The slide has changed since the button was drawn
        let Some(media) = media.filter(|media| media.slide == slide) else { return Ok(()) };
        let missing = || EngineError::NotFound { what: "media".into() };
        let item = media.items.get(item).ok_or_else(missing)?;
        // From now on every change of the slide clears
        ctx.slice_mut::<Show>()?.has_played = true;
        ctx.effect(Effect::PlayMedia(MediaCopy { mime: item.mime.clone(), bytes: item.bytes.clone() }));
        Ok(())
    }
}

/// Forgets the audio and video of a slide, and deletes the copies that a player was given.
pub(crate) fn drop_media(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    // Gone already with a closed document
    if let Ok(slides) = ctx.document_mut::<Slides>(doc) {
        slides.media = None;
    }
    // Asked for again after the first one was played: a player may still hold a copy, which then goes the next time
    if ctx.slice::<Show>()?.has_played {
        ctx.effect(Effect::ClearMedia);
    }
    Ok(())
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    installer.document_slice(Slides::default())?;
    // Read by themselves, and asked for by the UI
    installer.command::<Infos>()?;
    installer.command::<InfosRead>()?;
    installer.command::<Media>()?;
    installer.command::<MediaRead>()?;
    installer.command::<Play>()?;
    // Only presentations have slides
    installer.on(|view, event: &DocumentOpened, out| {
        let document = view.slice::<OpenDocuments>().and_then(|documents| documents.get(event.doc).cloned());
        if document.is_some_and(|document| document.kind == DocumentKind::Slides) {
            out.push(CommandRequest::of::<Infos>(event.doc));
        }
    });
    Ok(())
}
