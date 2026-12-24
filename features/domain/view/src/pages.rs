//! From the viewport to pictures and text: the sizes of the pages, the zoom that settles, what is asked for.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use vd_contracts::{
    CancelToken, DocId, EngineDocument, EngineError, OpenDocument, OpenDocuments, Origin, PagedHandle, PictureList,
    SharedHandle, SizePt,
};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Origins,
    Pool,
};
use vd_paged_view::handles::{page_count_of, page_size_of};
use vd_viewer_model::viewport::mounted_pages;

use crate::look::{Screen, is_within};
use crate::{PageContent, View};

/// How long the zoom stands still before pictures of it are asked for. A wheel or a pinch changes it every frame, and
/// each value would cost a render; until then the old pictures are stretched.
pub const ZOOM_SETTLE: Duration = Duration::from_millis(90);

/// For commands that only this feature's own jobs, timers and handlers may run.
pub(crate) fn internal(origins: &'static [Origin]) -> CommandMeta {
    CommandMeta { origins: Origins::Only(origins), ..CommandMeta::default() }
}

pub(crate) fn document(ctx: &Ctx<'_>, doc: DocId) -> Result<Arc<OpenDocument>, CommandError> {
    let missing = || EngineError::NotFound { what: "document".into() };
    Ok(ctx.slice::<OpenDocuments>()?.get(doc).cloned().ok_or_else(missing)?)
}

fn settle_key(doc: DocId) -> String {
    format!("view.settle/{}", doc.0)
}

fn content_key(doc: DocId, index: u32) -> JobKey {
    JobKey(format!("view.content/{}/{index}", doc.0))
}

/// Works out what is on screen after any change, and asks for what is missing there.
pub(crate) fn show(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    let view = ctx.document_mut::<View>(doc)?;
    if !view.is_ready() {
        return Ok(());
    }
    view.look();
    // The page to start on, once the zoom of the real viewport has given the pages their places
    if let Some(page) = view.own.restore.take() {
        go_to(view, page, None, false);
        view.look();
    }
    // The first scale is needed now, a later one when the zoom stands still
    let exact = view.exact_scale();
    let is_first = view.own.scale == 0.0;
    if is_first {
        view.own.scale = exact;
    }
    let is_settled = view.own.scale.to_bits() == exact.to_bits();
    let next = (!is_settled).then_some(exact);
    // Scrolling meanwhile does not start the wait again
    if std::mem::replace(&mut view.own.next_scale, next) != next {
        match next {
            Some(_) => ctx.schedule(&settle_key(doc), ZOOM_SETTLE, CommandRequest::of::<Settled>(doc)),
            None => ctx.cancel_timer(&settle_key(doc)),
        }
    }
    ask(ctx, doc)
}

/// Shows a page: its top, or a point in it (`offset_pt` below its top).
pub(crate) fn go_to(view: &mut View, page: u32, offset_pt: Option<f64>, is_smooth: bool) {
    // A number from the page box or a link may lie outside
    let last = u32::try_from(view.sizes.len()).unwrap_or(u32::MAX).saturating_sub(1);
    view.current = page.min(last);
    // One page at a time: the layout itself shows another one
    if view.mode == vd_contracts::PageLayoutMode::Single {
        return;
    }
    // "Fit page" fits this page now. The place is one in the new layout: the zoom changing later would undo the scroll
    view.own.glide = None;
    if view.is_ready() {
        view.refit();
    }
    view.show_place(offset_pt, is_smooth);
}

/// Asks for the pictures and the text of what is on screen. The pictures every time: `render` forgets the lists of a
/// tab that is not in front, and asking for what is there costs nothing.
fn ask(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    let handle = document(ctx, doc)?.handle.clone();
    let view = ctx.document_mut::<View>(doc)?;
    let wanted = view.wanted_pictures();
    if *view.pictures != wanted {
        view.pictures = Arc::new(wanted);
    }
    // Both features name the types of contracts, so the shape is one
    let plan = json!({ "doc": doc, "list": PictureList::Pages, "items": *view.pictures });
    // Text is kept while the page is near, read when it is seen, and asked for once: scrolling comes here every frame
    let mounted = mounted_pages(&view.layout, view.visible);
    view.contents.retain(|index, _| mounted.contains(index));
    let passed: Vec<u32> = view.own.reading.iter().copied().filter(|index| !mounted.contains(index)).collect();
    let is_seen = |index: &u32| view.visible.is_some_and(|visible| is_within(visible, *index));
    let missing: Vec<u32> =
        mounted.into_iter().filter(is_seen).filter(|index| !view.contents.contains_key(index)).collect();
    // Only what is not on its way yet
    view.own.reading.retain(|index| !passed.contains(index));
    let missing: Vec<u32> = missing.into_iter().filter(|index| view.own.reading.insert(*index)).collect();
    ctx.enqueue(CommandRequest::named("render.plan", plan));
    for index in passed {
        ctx.cancel_job(&content_key(doc, index));
    }
    for index in missing {
        read_content(ctx, doc, index, handle.clone());
    }
    Ok(())
}

/// What the UI shows of a document now. Sent when any of it changes, and with the first frame of a tab.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewportParams {
    pub doc: DocId,
    /// The area pages can use, without scrollbars, in CSS px.
    pub width: f64,
    pub height: f64,
    /// The scroll position in CSS px.
    pub left: f64,
    pub top: f64,
    /// Device pixels per CSS px.
    pub pixel_ratio: f64,
    /// The number of the last scroll that the UI has answered.
    pub scroll: u64,
}

pub struct Viewport;

impl Command for Viewport {
    const ID: &'static str = "view.viewport";
    type Params = ViewportParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, params: ViewportParams) -> Result<(), CommandError> {
        let ViewportParams { doc, width, height, left, top, pixel_ratio, scroll } = params;
        // A window without a size, or on no screen, has nothing to show; numbers that are none must not reach the maths
        let length = |value: f64| if value.is_finite() { value.max(0.0) } else { 0.0 };
        let pixel_ratio = if pixel_ratio.is_finite() && pixel_ratio > 0.0 { pixel_ratio } else { 1.0 };
        // What the UI measured, made safe
        let screen =
            Screen { width: length(width), height: length(height), left: length(left), top: length(top), pixel_ratio };
        ctx.document_mut::<View>(doc)?.see(screen, scroll);
        show(ctx, doc)
    }
}

/// The zoom stood still.
struct Settled;

impl Command for Settled {
    const ID: &'static str = "view.settled";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Timer])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        // Closed while it settled
        let Ok(view) = ctx.document_mut::<View>(doc) else { return Ok(()) };
        if let Some(scale) = view.own.next_scale.take() {
            view.own.scale = scale;
        }
        ask(ctx, doc)
    }
}

/// Reads the sizes of all pages. The engine lays the document out for it.
pub(crate) struct Measure;

impl Command for Measure {
    const ID: &'static str = "view.measure";
    type Params = DocId;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event, Origin::Command])
    }

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        // Closed again before its turn came
        let Ok(document) = document(ctx, doc) else { return Ok(()) };
        // The text belongs to the old layout
        let view = ctx.document_mut::<View>(doc)?;
        view.contents.clear();
        for index in std::mem::take(&mut view.own.reading) {
            ctx.cancel_job(&content_key(doc, index));
        }
        let handle = document.handle.clone();
        let run = move |env: &JobEnv<'_>| {
            let result = Some(read_sizes(&handle, env.cancel));
            CommandRequest::of::<Measured>(MeasuredParams { doc, result })
        };
        let key = Some(JobKey(format!("view.sizes/{}", doc.0)));
        ctx.start_job(JobSpec { pool: Pool::Io, key, name: "read the page sizes", run: Box::new(run) });
        Ok(())
    }
}

fn read_sizes(handle: &SharedHandle, cancel: &CancelToken) -> Result<Vec<SizePt>, EngineError> {
    let document = handle.lock();
    // A sheet has none
    let count = page_count_of(&document).unwrap_or(0);
    let mut sizes = Vec::new();
    for size in (0..count).map_while(|index| page_size_of(&document, index)) {
        // Another layout was asked for, or the document closed
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        sizes.push(size?);
    }
    Ok(sizes)
}

#[derive(Serialize, Deserialize)]
struct MeasuredParams {
    doc: DocId,
    #[serde(skip)]
    result: Option<Result<Vec<SizePt>, EngineError>>,
}

struct Measured;

impl Command for Measured {
    const ID: &'static str = "view.measured";
    type Params = MeasuredParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, MeasuredParams { doc, result }: MeasuredParams) -> Result<(), CommandError> {
        // Closed while they were read
        let Ok(view) = ctx.document_mut::<View>(doc) else { return Ok(()) };
        match result.unwrap_or(Err(EngineError::Cancelled)) {
            Ok(sizes) => {
                // A shorter document: the last page is as near as it gets
                let last = u32::try_from(sizes.len()).unwrap_or(u32::MAX).saturating_sub(1);
                view.current = view.current.min(last);
                view.sizes = Arc::new(sizes);
                view.failure = None;
            }
            Err(error) if error.is_gone() => return Ok(()),
            Err(error) => {
                view.failure = Some(error.describe());
                return Ok(());
            }
        }
        // Laying out may have found more pages and more to warn about
        ctx.enqueue(CommandRequest::named("documents.refresh", json!({ "doc": doc })));
        show(ctx, doc)
    }
}

fn read_content(ctx: &mut Ctx<'_>, doc: DocId, index: u32, handle: SharedHandle) {
    let run = move |env: &JobEnv<'_>| {
        let document = handle.lock();
        // Scrolled past while it waited: the next look asks again if it is needed
        let content = if env.cancel.is_cancelled() { None } else { content_of(&document, index) };
        CommandRequest::of::<ContentRead>(ContentParams { doc, index, content })
    };
    // One job for each page: they end one by one
    let key = Some(content_key(doc, index));
    ctx.start_job(JobSpec { pool: Pool::Io, key, name: "read the text of a page", run: Box::new(run) });
}

fn content_of(document: &EngineDocument, index: u32) -> Option<Arc<PageContent>> {
    // Slides answer the same questions with a trait of their own
    let paged: &dyn PagedHandle = match document {
        EngineDocument::Slides(slides) => {
            return Some(Arc::new(PageContent { runs: slides.text_runs(index), links: slides.links(index) }));
        }
        EngineDocument::Word(handle) => &**handle,
        EngineDocument::Pdf(handle) => &**handle,
        EngineDocument::Vector(handle) => &**handle,
        EngineDocument::Design(handle) => &**handle,
        EngineDocument::Sheet(_) => return None,
    };
    // Behind an `Arc`, because the state is copied and the text is not
    Some(Arc::new(PageContent { runs: paged.text_runs(index), links: paged.links(index) }))
}

#[derive(Serialize, Deserialize)]
struct ContentParams {
    doc: DocId,
    index: u32,
    #[serde(skip)]
    content: Option<Arc<PageContent>>,
}

struct ContentRead;

impl Command for ContentRead {
    const ID: &'static str = "view.contentRead";
    type Params = ContentParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, ContentParams { doc, index, content }: ContentParams) -> Result<(), CommandError> {
        // Closed, or scrolled away: only pages near the screen are kept
        let Ok(view) = ctx.document_mut::<View>(doc) else { return Ok(()) };
        view.own.reading.remove(&index);
        if let Some(content) = content.filter(|_| mounted_pages(&view.layout, view.visible).contains(&index)) {
            view.contents.insert(index, content);
        }
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    installer.command::<Viewport>()?;
    installer.command::<Settled>()?;
    // What the engine is asked
    installer.command::<Measure>()?;
    installer.command::<Measured>()?;
    installer.command::<ContentRead>()
}
