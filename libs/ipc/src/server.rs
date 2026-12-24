//! The engine's side: one thread runs the requests in the order they came, another reads frames, so a cancel is
//! applied while a request runs (ADR 0027).

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use vd_contracts::{
    CancelToken, DocumentEngine, EngineDocument, EngineError, EngineOpenRequest, FontFile, HandleBase, PagedHandle,
    PdfView, SheetHandle, SlidesHandle, WordView,
};

use crate::frame::{Frame, FrameKind, read_frame, write_frame};
use crate::message::{
    Answer, Blob, Call, EngineStats, OpenRequest, Opened, Request, Shape, WireCapabilities, WireError, decode_request,
};
use crate::validate::validate;
use crate::{PROTOCOL_VERSION, encode};

/// Most requests waiting for an answer, the running one included; the next is refused as busy.
pub const MAX_IN_FLIGHT: usize = 256;

/// The request that runs now.
struct Running {
    id: u32,
    cancel: CancelToken,
    /// When it has to stop, for the requests that have a deadline.
    deadline: Option<Instant>,
    timed_out: bool,
}

#[derive(Default)]
struct State {
    waiting: VecDeque<Frame>,
    running: Option<Running>,
    /// The app is gone or speaks another protocol: nothing is started or answered any more.
    closed: bool,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    output: Mutex<Box<dyn Write + Send>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn reply(&self, id: u32, answer: Result<Answer, EngineError>) {
        let encoded = encode(answer.map_err(WireError));
        // An answer that cannot be written becomes an error the caller can read
        let sent = encoded.and_then(|body| self.write(id, &body.parts()));
        if let Err(error) = sent
            && let Ok(body) = encode(Err::<Answer, _>(WireError(error)))
        {
            // A second failure means that the app is gone; the reader sees that too
            self.write(id, &body.parts()).ok();
        }
    }

    fn write(&self, id: u32, parts: &[&[u8]]) -> Result<(), EngineError> {
        let too_large = |_| EngineError::Limit { limit: "maxFrameBytes".into(), value: None, max: None };
        write_frame(&mut *lock(&self.output), FrameKind::Response, id, parts).map_err(too_large)
    }

    /// Applies one frame the moment it arrives.
    fn accept(&self, frame: Frame) {
        let mut state = lock(&self.state);
        match frame.kind {
            FrameKind::Request => {
                // Waiting and running together are bounded, so the app cannot pile up work
                if state.waiting.len() + usize::from(state.running.is_some()) >= MAX_IN_FLIGHT {
                    drop(state);
                    self.reply(frame.id, Err(EngineError::Validation { field: "busy".into() }));
                    return;
                }
                state.waiting.push_back(frame);
                self.changed.notify_all();
            }
            FrameKind::Cancel => {
                // One that waits never reaches the engine, but still gets its one answer
                if let Some(at) = state.waiting.iter().position(|waiting| waiting.id == frame.id) {
                    state.waiting.remove(at);
                    drop(state);
                    self.reply(frame.id, Err(EngineError::Cancelled));
                } else if let Some(running) = state.running.as_ref().filter(|running| running.id == frame.id) {
                    running.cancel.cancel();
                }
            }
            // Only the engine sends answers
            FrameKind::Response => {}
        }
    }

    /// Ends the service: what runs is cancelled, what waits is dropped, since its caller is gone too.
    fn close(&self) {
        let mut state = lock(&self.state);
        // Seen by the running loop, the watcher and every later frame
        state.closed = true;
        state.waiting.clear();
        // A long call notices at its next check
        if let Some(running) = &state.running {
            running.cancel.cancel();
        }
        self.changed.notify_all();
    }

    /// Waits for the next request; `None` at the end.
    fn next(&self) -> Option<Frame> {
        let mut state = lock(&self.state);
        loop {
            if state.closed {
                return None;
            }
            // Requests start in the order they came
            if let Some(frame) = state.waiting.pop_front() {
                // Running from here on, so a cancel never falls between
                let cancel = CancelToken::default();
                state.running = Some(Running { id: frame.id, cancel, deadline: None, timed_out: false });
                return Some(frame);
            }
            state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Starts the clock of the running request and returns its token.
    fn arm(&self, limit: Option<Duration>) -> CancelToken {
        let mut state = lock(&self.state);
        let Some(running) = &mut state.running else { return CancelToken::default() };
        // No deadline when the limit is past the end of the clock
        running.deadline = limit.and_then(|limit| Instant::now().checked_add(limit));
        let cancel = running.cancel.clone();
        self.changed.notify_all();
        cancel
    }

    /// Cancels the running request when its time is up; ends with the service.
    fn watch_deadlines(&self) {
        let mut state = lock(&self.state);
        while !state.closed {
            // One that timed out already is only waited for
            let armed = state.running.as_mut().filter(|running| !running.timed_out);
            let deadline = armed.as_ref().and_then(|running| running.deadline);
            // Sleep until something changes, or until the deadline that is armed now
            let Some((running, deadline)) = armed.zip(deadline) else {
                state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            let left = deadline.saturating_duration_since(Instant::now());
            // Marked before the cancel, so the answer says "timeout" and not "cancelled"
            if left.is_zero() {
                running.timed_out = true;
                running.cancel.cancel();
                continue;
            }
            state = self.changed.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

/// Serves `engine` until `input` ends or carries something that is no frame. `on_end` is called from the reading thread
/// at that moment, also while a request is stuck: the process ends itself there, so a dead app leaves no engine.
pub fn serve(
    engine: &dyn DocumentEngine,
    stats: &dyn Fn() -> EngineStats,
    mut input: impl Read + Send + 'static,
    output: impl Write + Send + 'static,
    on_end: impl FnOnce() + Send + 'static,
) {
    // Three threads: reading, watching the deadline, and this one, which runs the requests
    let shared =
        Arc::new(Shared { state: Mutex::default(), changed: Condvar::new(), output: Mutex::new(Box::new(output)) });
    let reader = shared.clone();
    std::thread::spawn(move || {
        // A frame that cannot be read ends the connection: nothing after it can be trusted
        while let Ok(frame) = read_frame(&mut input) {
            reader.accept(frame);
        }
        reader.close();
        on_end();
    });
    let watcher = shared.clone();
    std::thread::spawn(move || watcher.watch_deadlines());

    let mut host = Host { engine, stats, documents: HashMap::new(), last_doc: 0 };
    while let Some(Frame { id, body, .. }) = shared.next() {
        let answer = host.answer(&shared, body);
        // Taken before the reply: a cancel from now on is about a request that has ended
        lock(&shared.state).running = None;
        shared.reply(id, answer);
    }
}

/// An open document with the time its searches and recalculations may take.
struct Document {
    handle: EngineDocument,
    limit: Duration,
}

struct Host<'a> {
    engine: &'a dyn DocumentEngine,
    stats: &'a dyn Fn() -> EngineStats,
    documents: HashMap<u32, Document>,
    last_doc: u32,
}

impl Host<'_> {
    fn answer(&mut self, shared: &Shared, body: Vec<u8>) -> Result<Answer, EngineError> {
        // Unknown requests, wrong types and values out of range never reach the engine
        let request = decode_request(body).ok_or_else(|| EngineError::Validation { field: "request".into() })?;
        validate(&request)?;
        let doc = match &request {
            Request::Call { doc, .. } => Some(*doc),
            _ => None,
        };
        let limit = self.limit_of(&request);
        let cancel = shared.arm(limit.map(|(limit, _)| limit));
        // A bug in a reader costs its document, not the process
        let result = catch_unwind(AssertUnwindSafe(|| self.run(request, &cancel))).unwrap_or_else(|_| {
            if let Some(doc) = doc {
                self.documents.remove(&doc);
            }
            Err(EngineError::Engine { message: "the engine hit an internal error".into() })
        });
        let timed_out = lock(&shared.state).running.as_ref().is_some_and(|running| running.timed_out);
        // Past the deadline or cancelled: that is the answer, whatever the call returned
        let stopped = match limit {
            Some((_, operation)) if timed_out => Some(EngineError::Timeout { operation: operation.into() }),
            _ if cancel.is_cancelled() => Some(EngineError::Cancelled),
            _ => None,
        };
        let Some(stopped) = stopped else { return result };
        // Nobody will hear of a document opened for a request given up
        if let Ok(Answer::Opened(opened)) = result {
            self.documents.remove(&opened.doc);
        }
        Err(stopped)
    }

    /// The deadline of a request and the name of its operation. The app adds its grace time to the same numbers.
    fn limit_of(&self, request: &Request) -> Option<(Duration, &'static str)> {
        match request {
            // `$SRC` has deadlines on these three only
            Request::Open(open) => Some((Duration::from_millis(open.limits.max_open_millis), "open")),
            Request::Call { doc, call } => {
                // The limit the document was opened with
                let limit = self.documents.get(doc)?.limit;
                call.timed_operation().map(|operation| (limit, operation))
            }
            _ => None,
        }
    }

    fn run(&mut self, request: Request, cancel: &CancelToken) -> Result<Answer, EngineError> {
        match request {
            // Another version is a broken install: refuse before anything is misread
            Request::Hello { version } if version == PROTOCOL_VERSION => Ok(Answer::Hello {
                version,
                api_version: self.engine.api_version(),
                capabilities: Box::new(WireCapabilities(self.engine.capabilities().clone())),
            }),
            Request::Hello { .. } => Err(EngineError::Validation { field: "version".into() }),
            Request::RegisterFonts { fonts } => {
                let fonts: Vec<FontFile> = fonts.into_iter().map(FontFile::from).collect();
                self.engine.register_fonts(&fonts).map(|()| Answer::Done)
            }
            // The content sniff and the opening
            Request::Detect { head, name } => Ok(Answer::Detection(self.engine.detect(&head.0, &name))),
            Request::Open(open) => self.open(*open, cancel),
            // The handle goes with the document; closing twice is harmless
            Request::Close { doc } => {
                self.documents.remove(&doc);
                Ok(Answer::Done)
            }
            // Open documents are not touched
            Request::ReleaseMemory => {
                self.engine.release_memory();
                Ok(Answer::Done)
            }
            Request::Stats => {
                let documents = u32::try_from(self.documents.len()).unwrap_or(u32::MAX);
                Ok(Answer::Stats(EngineStats { documents, ..(self.stats)() }))
            }
            Request::Call { doc, call } => {
                let not_found = || EngineError::NotFound { what: "document".into() };
                call_document(&mut self.documents.get_mut(&doc).ok_or_else(not_found)?.handle, call, cancel)
            }
        }
    }

    fn open(&mut self, open: OpenRequest, cancel: &CancelToken) -> Result<Answer, EngineError> {
        // Searches in this document get the same limit
        let limit = Duration::from_millis(open.limits.max_open_millis);
        let request = EngineOpenRequest {
            name: open.name,
            bytes: open.bytes.0,
            password: open.password.map(Into::into),
            limits: open.limits,
            today: open.today,
        };
        let handle = self.engine.open(request, cancel)?;
        let (info, shape) = describe(&handle);
        // Ids only grow, so a late call for a closed document never reaches a new one
        self.last_doc = self.last_doc.wrapping_add(1);
        self.documents.insert(self.last_doc, Document { handle, limit });
        Ok(Answer::Opened(Box::new(Opened { doc: self.last_doc, info, shape })))
    }
}

/// The facts that are sent once, when the document opens.
fn describe(document: &EngineDocument) -> (vd_contracts::DocumentInfo, Shape) {
    let paged = |handle: &dyn PagedHandle| (handle.info().clone(), Shape::Paged { pages: pages(handle) });
    match document {
        // Four kinds share the paged shape
        EngineDocument::Word(handle) => paged(&**handle),
        EngineDocument::Pdf(handle) => paged(&**handle),
        EngineDocument::Vector(handle) => paged(&**handle),
        EngineDocument::Design(handle) => paged(&**handle),
        // A deck has one size, a workbook has tabs
        EngineDocument::Slides(handle) => {
            (handle.info().clone(), Shape::Slides { count: handle.slide_count(), size: handle.slide_size() })
        }
        EngineDocument::Sheet(handle) => (handle.info().clone(), Shape::Sheet { sheets: handle.sheets().to_vec() }),
    }
}

fn pages(handle: &dyn PagedHandle) -> Vec<Option<vd_contracts::SizePt>> {
    (0..handle.page_count()).map(|page| handle.page_size(page).ok()).collect()
}

fn unsupported() -> EngineError {
    EngineError::Validation { field: "kind".into() }
}

fn bitmap(bitmap: vd_contracts::Bitmap) -> Answer {
    Answer::Bitmap { width: bitmap.width, height: bitmap.height, rgba: Blob(bitmap.rgba) }
}

fn call_document(document: &mut EngineDocument, call: Call, cancel: &CancelToken) -> Result<Answer, EngineError> {
    // Calls every document answers, then the two view changes, which need the handle itself
    match call {
        Call::Warnings => return Ok(Answer::Warnings(base(document).warnings())),
        Call::MissingFonts => return Ok(Answer::Names(base(document).missing_fonts())),
        Call::SetWordView(view) => return set_word_view(document, view),
        Call::SetPaper(view) => return set_paper(document, view),
        _ => {}
    }
    // The rest by shape
    match document {
        EngineDocument::Word(handle) => call_paged(&**handle, call, cancel),
        EngineDocument::Pdf(handle) => call_paged(&**handle, call, cancel),
        EngineDocument::Vector(handle) => call_paged(&**handle, call, cancel),
        EngineDocument::Design(handle) => call_paged(&**handle, call, cancel),
        EngineDocument::Slides(handle) => call_slides(&mut **handle, call, cancel),
        EngineDocument::Sheet(handle) => call_sheet(&mut **handle, call, cancel),
    }
}

fn base(document: &EngineDocument) -> &dyn HandleBase {
    match document {
        // The same trait under every kind
        EngineDocument::Word(handle) => &**handle,
        EngineDocument::Pdf(handle) => &**handle,
        EngineDocument::Vector(handle) => &**handle,
        EngineDocument::Design(handle) => &**handle,
        // The two that are not paged
        EngineDocument::Slides(handle) => &**handle,
        EngineDocument::Sheet(handle) => &**handle,
    }
}

/// The page count can change with the layout, so the new sizes are the answer.
fn set_word_view(document: &mut EngineDocument, view: WordView) -> Result<Answer, EngineError> {
    let EngineDocument::Word(handle) = document else { return Err(unsupported()) };
    handle.set_view(view)?;
    Ok(Answer::Pages(pages(&**handle)))
}

fn set_paper(document: &mut EngineDocument, view: PdfView) -> Result<Answer, EngineError> {
    match document {
        // The three kinds with fixed pages
        EngineDocument::Pdf(handle) => handle.set_view(view),
        EngineDocument::Vector(handle) => handle.set_view(view),
        EngineDocument::Design(handle) => handle.set_view(view),
        // Word has its own view, the others have no paper
        _ => return Err(unsupported()),
    }
    Ok(Answer::Done)
}

fn call_paged(handle: &dyn PagedHandle, call: Call, cancel: &CancelToken) -> Result<Answer, EngineError> {
    // One arm per method of `PagedHandle`
    Ok(match call {
        Call::Pages => Answer::Pages(pages(handle)),
        Call::PageSize { page } => Answer::Size(handle.page_size(page)?),
        Call::Render(request) => bitmap(handle.render(&request, cancel)?),
        Call::RenderArea(request) => bitmap(handle.render_area(&request, cancel)?),
        Call::HitTest { page, point } => Answer::Hit(handle.hit_test(page, point)),
        Call::SelectionRects { from, to } => {
            Answer::Rects(handle.selection_rects(from, to).into_iter().map(Into::into).collect())
        }
        // Text and structure
        Call::TextRuns { page } => Answer::Runs(handle.text_runs(page)),
        Call::Text { range } => Answer::Text(handle.text(range)),
        Call::Find { query, options } => Answer::Hits(handle.find(&query, &options, cancel)?),
        Call::Outline => Answer::Outline(handle.outline()),
        Call::Links { page } => Answer::Links(handle.links(page)),
        // A call of another kind of document
        _ => return Err(unsupported()),
    })
}

fn call_slides(handle: &mut dyn SlidesHandle, call: Call, cancel: &CancelToken) -> Result<Answer, EngineError> {
    // One arm per method of `SlidesHandle`, then those of its show
    Ok(match call {
        Call::SlideInfo { slide } => Answer::SlideInfo(Box::new(handle.slide_info(slide)?)),
        Call::RenderSlide(request) => bitmap(handle.render(&request, cancel)?),
        Call::Links { page } => Answer::Links(handle.links(page)),
        Call::TextRuns { page } => Answer::Runs(handle.text_runs(page)),
        Call::HitTest { page, point } => Answer::Hit(handle.hit_test(page, point)),
        Call::Media { slide } => Answer::Media(handle.media(slide)),
        Call::Find { query, options } => Answer::Hits(handle.find(&query, &options, cancel)?),
        Call::Outline => Answer::Outline(handle.outline()),
        // The show keeps its place between calls
        Call::ShowStart(options) => Answer::Step(Some(handle.show().start(&options)?)),
        Call::ShowCurrent => Answer::Step(handle.show().current()),
        Call::ShowNext => Answer::Step(handle.show().next()),
        Call::ShowPrevious => Answer::Step(handle.show().previous()),
        Call::ShowGoto { slide } => Answer::Step(Some(handle.show().goto(slide)?)),
        Call::ShowFrame { time_ms, scale } => bitmap(handle.show().frame(time_ms, scale, cancel)?),
        Call::CustomShows => Answer::Names(handle.show().custom_shows()),
        // A call of another kind of document
        _ => return Err(unsupported()),
    })
}

fn call_sheet(handle: &mut dyn SheetHandle, call: Call, cancel: &CancelToken) -> Result<Answer, EngineError> {
    // One arm per method of `SheetHandle`
    Ok(match call {
        Call::Styles => Answer::Styles(handle.styles()),
        Call::Geometry { sheet } => Answer::geometry(handle.geometry(sheet)?),
        Call::Window { sheet, range } => Answer::Cells(handle.window(sheet, range)?),
        Call::Objects { sheet } => Answer::Objects(Box::new(handle.objects(sheet)?)),
        Call::CellInfo { sheet, row, col } => Answer::CellInfo(handle.cell_info(sheet, row, col)?),
        Call::SheetPicture { sheet, picture, scale } => bitmap(handle.picture(sheet, picture, scale, cancel)?),
        Call::Find { query, options } => Answer::Hits(handle.find(&query, &options, cancel)?),
        Call::Outline => Answer::Outline(handle.outline()),
        Call::Recalc { sheet } => {
            handle.recalc(sheet, cancel)?;
            Answer::Done
        }
        // A call of another kind of document
        _ => return Err(unsupported()),
    })
}
