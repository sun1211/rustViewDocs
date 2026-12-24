//! Open documents that live in the engine process. A method that cannot fail in the contract answers "nothing" when the
//! engine is gone; the next one that can fail says so, and the supervisor closes the document.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use vd_contracts::{
    AreaRenderRequest, Bitmap, CancelToken, CellInfo, CellRange, CellView, DesignHandle, DocumentInfo, DocumentKind,
    EngineDocument, EngineError, FindHit, FindOptions, HandleBase, Hit, LinkRegion, MediaItem, OutlineItem, PageRect,
    PageRenderRequest, PagedHandle, PdfHandle, PdfView, PointPt, Pos, SheetGeometry, SheetHandle, SheetObjects,
    SheetPicture, SheetSummary, ShowStartOptions, ShowStep, SizePt, SlideInfo, SlideRenderRequest, SlideShow,
    SlidesHandle, StyleRecord, TextRun, VectorHandle, Warning, WordHandle, WordView,
};
use vd_ipc::{Answer, Call, Connection, Opened, Request, Shape};

/// An answer of another type than the call has: the two sides disagree about the protocol.
pub(crate) fn unexpected() -> EngineError {
    EngineError::Engine { message: "the engine gave an unexpected answer".into() }
}

/// Takes the value out of the answer a call must have.
macro_rules! value_of {
    ($result:expr, $pattern:pat => $value:expr) => {
        match $result {
            Ok($pattern) => Ok($value),
            Ok(_) => Err(unexpected()),
            Err(error) => Err(error),
        }
    };
}
pub(crate) use value_of;

/// The document on the other side; dropping it closes it there.
struct Link {
    connection: Arc<Connection>,
    /// Pictures asked for, counted over all documents.
    renders: Arc<AtomicU64>,
    doc: u32,
    info: DocumentInfo,
    /// The deadline of find and recalculation: the open limit, as `$SRC` has it.
    limit: Duration,
}

impl Link {
    fn call(&self, call: Call, cancel: &CancelToken) -> Result<Answer, EngineError> {
        let deadline = call.timed_operation().map(|_| self.limit);
        self.connection.call(Request::Call { doc: self.doc, call }, deadline, cancel)
    }

    /// A call nobody cancels.
    fn ask(&self, call: Call) -> Result<Answer, EngineError> {
        self.call(call, &CancelToken::default())
    }

    fn bitmap(&self, call: Call, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.renders.fetch_add(1, Ordering::Relaxed);
        let answer = self.call(call, cancel);
        let bitmap =
            value_of!(answer, Answer::Bitmap { width, height, rgba } => Bitmap { width, height, rgba: rgba.0 })?;
        // The painter trusts the size, so the pixels must fill it
        let bytes = u64::from(bitmap.width) * u64::from(bitmap.height) * 4;
        if bitmap.rgba.len() as u64 != bytes { Err(unexpected()) } else { Ok(bitmap) }
    }

    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        let call = Call::Find { query: query.to_owned(), options: *options };
        value_of!(self.call(call, cancel), Answer::Hits(hits) => hits)
    }

    fn outline(&self) -> Vec<OutlineItem> {
        value_of!(self.ask(Call::Outline), Answer::Outline(items) => items).unwrap_or_default()
    }

    fn links(&self, page: u32) -> Vec<LinkRegion> {
        value_of!(self.ask(Call::Links { page }), Answer::Links(links) => links).unwrap_or_default()
    }

    fn text_runs(&self, page: u32) -> Vec<TextRun> {
        value_of!(self.ask(Call::TextRuns { page }), Answer::Runs(runs) => runs).unwrap_or_default()
    }

    fn hit_test(&self, page: u32, point: PointPt) -> Option<Hit> {
        value_of!(self.ask(Call::HitTest { page, point }), Answer::Hit(hit) => hit).ok().flatten()
    }

    fn names(&self, call: Call) -> Vec<String> {
        value_of!(self.ask(call), Answer::Names(names) => names).unwrap_or_default()
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // Not waited for: the engine closes it when its turn comes
        self.connection.post(Request::Close { doc: self.doc });
    }
}

/// The handle for a document the engine opened.
pub(crate) fn remote_document(
    connection: Arc<Connection>,
    opened: Opened,
    limit: Duration,
    renders: Arc<AtomicU64>,
) -> Result<EngineDocument, EngineError> {
    let Opened { doc, info, shape } = opened;
    let kind = info.kind;
    let link = Link { connection, renders, doc, info, limit };
    // The shape must be the one of the kind; `link` closes the document when it is not
    Ok(match (kind, shape) {
        (DocumentKind::Word, Shape::Paged { pages }) => EngineDocument::Word(Box::new(Paged { link, pages })),
        (DocumentKind::Pdf, Shape::Paged { pages }) => EngineDocument::Pdf(Box::new(Paged { link, pages })),
        (DocumentKind::Vector, Shape::Paged { pages }) => EngineDocument::Vector(Box::new(Paged { link, pages })),
        (DocumentKind::Design, Shape::Paged { pages }) => EngineDocument::Design(Box::new(Paged { link, pages })),
        (DocumentKind::Slides, Shape::Slides { count, size }) => {
            EngineDocument::Slides(Box::new(Slides { show: Show(link), count, size }))
        }
        (DocumentKind::Sheet, Shape::Sheet { sheets }) => EngineDocument::Sheet(Box::new(Sheet { link, sheets })),
        // A kind with the shape of another
        _ => return Err(unexpected()),
    })
}

/// The four methods of every handle, from its link.
macro_rules! handle_base {
    ($handle:ident, $($link:tt)+) => {
        impl HandleBase for $handle {
            fn kind(&self) -> DocumentKind {
                self.$($link)+.info.kind
            }

            fn info(&self) -> &DocumentInfo {
                &self.$($link)+.info
            }

            fn warnings(&self) -> Vec<Warning> {
                value_of!(self.$($link)+.ask(Call::Warnings), Answer::Warnings(warnings) => warnings).unwrap_or_default()
            }

            fn missing_fonts(&self) -> Vec<String> {
                self.$($link)+.names(Call::MissingFonts)
            }
        }
    };
}

/// Word, PDF, vector and design documents.
struct Paged {
    link: Link,
    /// Known since the open, so layout asks nothing over the channel.
    pages: Vec<Option<SizePt>>,
}

handle_base!(Paged, link);

impl PagedHandle for Paged {
    fn page_count(&self) -> u32 {
        u32::try_from(self.pages.len()).unwrap_or(u32::MAX)
    }

    fn page_size(&self, index: u32) -> Result<SizePt, EngineError> {
        // A page without a size, or past the end: the engine has the error
        match self.pages.get(index as usize) {
            Some(Some(size)) => Ok(*size),
            _ => value_of!(self.link.ask(Call::PageSize { page: index }), Answer::Size(size) => size),
        }
    }

    fn render(&self, request: &PageRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.link.bitmap(Call::Render(*request), cancel)
    }

    fn render_area(&self, request: &AreaRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.link.bitmap(Call::RenderArea(*request), cancel)
    }

    fn hit_test(&self, page: u32, point: PointPt) -> Option<Hit> {
        self.link.hit_test(page, point)
    }

    fn selection_rects(&self, from: Pos, to: Pos) -> Vec<PageRect> {
        let rects = value_of!(self.link.ask(Call::SelectionRects { from, to }), Answer::Rects(rects) => rects);
        rects.unwrap_or_default().into_iter().map(Into::into).collect()
    }

    fn text_runs(&self, page: u32) -> Vec<TextRun> {
        self.link.text_runs(page)
    }

    fn text(&self, range: Option<(Pos, Pos)>) -> String {
        value_of!(self.link.ask(Call::Text { range }), Answer::Text(text) => text).unwrap_or_default()
    }

    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        self.link.find(query, options, cancel)
    }

    fn outline(&self) -> Vec<OutlineItem> {
        self.link.outline()
    }

    fn links(&self, page: u32) -> Vec<LinkRegion> {
        self.link.links(page)
    }
}

impl WordHandle for Paged {
    fn set_view(&mut self, view: WordView) -> Result<(), EngineError> {
        // A new layout has new pages
        self.pages = value_of!(self.link.ask(Call::SetWordView(view)), Answer::Pages(pages) => pages)?;
        Ok(())
    }
}

/// The paper of the kinds with fixed pages.
macro_rules! paper_view {
    ($($handle:ident),+) => {
        $(impl $handle for Paged {
            fn set_view(&mut self, view: PdfView) {
                // The contract has no error here: a dead engine shows at the next render
                self.link.ask(Call::SetPaper(view)).ok();
            }
        })+
    };
}

paper_view!(PdfHandle, VectorHandle, DesignHandle);

struct Slides {
    show: Show,
    count: u32,
    size: SizePt,
}

handle_base!(Slides, show.0);

impl SlidesHandle for Slides {
    fn slide_count(&self) -> u32 {
        self.count
    }

    fn slide_size(&self) -> SizePt {
        self.size
    }

    fn slide_info(&self, index: u32) -> Result<SlideInfo, EngineError> {
        value_of!(self.show.0.ask(Call::SlideInfo { slide: index }), Answer::SlideInfo(info) => *info)
    }

    fn render(&self, request: &SlideRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.show.0.bitmap(Call::RenderSlide(*request), cancel)
    }

    fn links(&self, index: u32) -> Vec<LinkRegion> {
        self.show.0.links(index)
    }

    fn text_runs(&self, index: u32) -> Vec<TextRun> {
        self.show.0.text_runs(index)
    }

    fn hit_test(&self, index: u32, point: PointPt) -> Option<Hit> {
        self.show.0.hit_test(index, point)
    }

    fn media(&self, index: u32) -> Vec<MediaItem> {
        value_of!(self.show.0.ask(Call::Media { slide: index }), Answer::Media(items) => items).unwrap_or_default()
    }

    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        self.show.0.find(query, options, cancel)
    }

    fn outline(&self) -> Vec<OutlineItem> {
        self.show.0.outline()
    }

    fn show(&mut self) -> &mut dyn SlideShow {
        &mut self.show
    }
}

/// The show keeps its place in the engine.
struct Show(Link);

impl Show {
    fn step(&self, call: Call) -> Result<Option<ShowStep>, EngineError> {
        value_of!(self.0.ask(call), Answer::Step(step) => step)
    }
}

impl SlideShow for Show {
    fn start(&mut self, options: &ShowStartOptions) -> Result<ShowStep, EngineError> {
        self.step(Call::ShowStart(options.clone()))?.ok_or_else(unexpected)
    }

    fn current(&self) -> Option<ShowStep> {
        self.step(Call::ShowCurrent).ok().flatten()
    }

    fn next(&mut self) -> Option<ShowStep> {
        self.step(Call::ShowNext).ok().flatten()
    }

    fn previous(&mut self) -> Option<ShowStep> {
        self.step(Call::ShowPrevious).ok().flatten()
    }

    fn goto(&mut self, slide: u32) -> Result<ShowStep, EngineError> {
        self.step(Call::ShowGoto { slide })?.ok_or_else(unexpected)
    }

    fn frame(&self, time_ms: f64, scale: f64, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.0.bitmap(Call::ShowFrame { time_ms, scale }, cancel)
    }

    fn custom_shows(&self) -> Vec<String> {
        self.0.names(Call::CustomShows)
    }
}

struct Sheet {
    link: Link,
    sheets: Vec<SheetSummary>,
}

handle_base!(Sheet, link);

impl SheetHandle for Sheet {
    fn sheets(&self) -> &[SheetSummary] {
        &self.sheets
    }

    fn styles(&self) -> Vec<StyleRecord> {
        value_of!(self.link.ask(Call::Styles), Answer::Styles(styles) => styles).unwrap_or_default()
    }

    fn geometry(&self, sheet: u32) -> Result<SheetGeometry, EngineError> {
        self.link.ask(Call::Geometry { sheet })?.into_geometry().ok_or_else(unexpected)
    }

    fn window(&self, sheet: u32, range: CellRange) -> Result<Vec<CellView>, EngineError> {
        value_of!(self.link.ask(Call::Window { sheet, range }), Answer::Cells(cells) => cells)
    }

    fn objects(&self, sheet: u32) -> Result<SheetObjects, EngineError> {
        value_of!(self.link.ask(Call::Objects { sheet }), Answer::Objects(objects) => *objects)
    }

    fn cell_info(&self, sheet: u32, row: u32, col: u32) -> Result<CellInfo, EngineError> {
        value_of!(self.link.ask(Call::CellInfo { sheet, row, col }), Answer::CellInfo(info) => info)
    }

    fn picture(
        &self,
        sheet: u32,
        picture: SheetPicture,
        scale: f64,
        cancel: &CancelToken,
    ) -> Result<Bitmap, EngineError> {
        self.link.bitmap(Call::SheetPicture { sheet, picture, scale }, cancel)
    }

    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        self.link.find(query, options, cancel)
    }

    fn outline(&self) -> Vec<OutlineItem> {
        self.link.outline()
    }

    fn recalc(&mut self, sheet: Option<u32>, cancel: &CancelToken) -> Result<(), EngineError> {
        value_of!(self.link.call(Call::Recalc { sheet }, cancel), Answer::Done => ())
    }
}
