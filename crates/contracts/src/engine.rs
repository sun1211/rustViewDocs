//! The only door to document parsing (`$SRC` `interfaces/document-engine.ts`). View-only by construction: no
//! handle can change a document. `dispose()` of `$SRC` is `Drop` here.

use crate::control::{CancelToken, CivilDateTime, Secret};
use crate::error::EngineError;
use crate::models::{
    Bitmap, DocumentInfo, DocumentKind, EngineDetection, FindHit, FindOptions, FontFile, Hit, LinkRegion, OpenLimits,
    OutlineItem, Pos, TextRun, Warning,
};
use crate::sheet::{
    CellInfo, CellRange, CellView, SheetGeometry, SheetObjects, SheetPicture, SheetSummary, StyleRecord,
};
use crate::slides::{MediaItem, ShowStartOptions, ShowStep, SlideInfo, SlideRenderRequest};
use crate::units::{PointPt, RectPt, SizePt};
use crate::view::{AreaRenderRequest, PageRenderRequest, PdfView, WordView};
use std::sync::Arc;

/// The contract version: 2 added `pdf`, 3 `vector`, 4 `design`.
pub const ENGINE_API_VERSION: u32 = 4;

/// What the engine can do for one kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KindCapabilities {
    /// Source formats read (extension-like ids).
    pub formats: Vec<String>,
    /// Encrypted files open with a password.
    pub password: bool,
    /// Legacy binary formats among `formats`.
    pub legacy: Vec<String>,
    /// Sheet recalculation is available.
    pub recalc: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EngineCapabilities {
    pub word: KindCapabilities,
    pub sheet: KindCapabilities,
    pub slides: KindCapabilities,
    pub pdf: KindCapabilities,
    pub vector: KindCapabilities,
    pub design: KindCapabilities,
}

impl EngineCapabilities {
    #[must_use]
    pub fn of(&self, kind: DocumentKind) -> &KindCapabilities {
        // One field per kind rather than a map: a kind without an entry cannot exist
        // The match is exhaustive, so a new kind fails to compile here
        match kind {
            DocumentKind::Word => &self.word,
            DocumentKind::Sheet => &self.sheet,
            DocumentKind::Slides => &self.slides,
            DocumentKind::Pdf => &self.pdf,
            DocumentKind::Vector => &self.vector,
            DocumentKind::Design => &self.design,
        }
    }
}

/// Bytes plus limits, never a path. The password lives in memory only.
#[derive(Clone, Debug)]
pub struct EngineOpenRequest {
    pub name: String,
    pub bytes: Arc<[u8]>,
    pub password: Option<Secret>,
    pub limits: OpenLimits,
    /// What `TODAY()`, `NOW()` and date fields see; the engine reads no clock.
    pub today: CivilDateTime,
}

pub trait DocumentEngine: Send + Sync {
    fn api_version(&self) -> u32;
    fn capabilities(&self) -> &EngineCapabilities;
    /// The authoritative content sniff; `None` = not a supported document.
    fn detect(&self, head: &[u8], name: &str) -> Option<EngineDetection>;
    fn open(&self, request: EngineOpenRequest, cancel: &CancelToken) -> Result<EngineDocument, EngineError>;
    /// Adds fonts; a second registration of an id changes nothing.
    fn register_fonts(&self, fonts: &[FontFile]) -> Result<(), EngineError>;
    /// Drops what can be rebuilt, so a hidden or idle app holds less; open documents are unaffected.
    fn release_memory(&self) {}
}

/// Common to every open document.
pub trait HandleBase: Send {
    fn kind(&self) -> DocumentKind;
    fn info(&self) -> &DocumentInfo;
    /// What the reader skipped or approximated.
    /// Grows as parts are first drawn (a slide reports what it skipped when it is rendered), hence owned.
    fn warnings(&self) -> Vec<Warning>;
    /// Font families the document asks for that were substituted.
    fn missing_fonts(&self) -> Vec<String>;
}

/// A rectangle on a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageRect {
    pub page: u32,
    pub rect: RectPt,
}

/// The paged shape Word, PDF, vector and design share.
pub trait PagedHandle: HandleBase {
    fn page_count(&self) -> u32;
    /// Size in points; an index past the end is an error.
    fn page_size(&self, index: u32) -> Result<SizePt, EngineError>;
    fn render(&self, request: &PageRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError>;
    fn render_area(&self, request: &AreaRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError>;
    fn hit_test(&self, page: u32, point: PointPt) -> Option<Hit>;
    fn selection_rects(&self, from: Pos, to: Pos) -> Vec<PageRect>;
    fn text_runs(&self, page: u32) -> Vec<TextRun>;
    /// All text, or the text between two positions.
    fn text(&self, range: Option<(Pos, Pos)>) -> String;
    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError>;
    fn outline(&self) -> Vec<OutlineItem>;
    fn links(&self, page: u32) -> Vec<LinkRegion>;
}

pub trait WordHandle: PagedHandle {
    /// Changes the layout or paper; the page count may change.
    fn set_view(&mut self, view: WordView) -> Result<(), EngineError>;
}

/// Fixed pages: the crop box after rotation, in points.
pub trait PdfHandle: PagedHandle {
    fn set_view(&mut self, view: PdfView);
}

/// One page per artboard.
pub trait VectorHandle: PagedHandle {
    fn set_view(&mut self, view: PdfView);
}

/// One page per screen.
pub trait DesignHandle: PagedHandle {
    fn set_view(&mut self, view: PdfView);
}

/// The slide-show state machine.
pub trait SlideShow {
    fn start(&mut self, options: &ShowStartOptions) -> Result<ShowStep, EngineError>;
    fn current(&self) -> Option<ShowStep>;
    /// One click or slide on; `None` when the show has ended.
    fn next(&mut self) -> Option<ShowStep>;
    fn previous(&mut self) -> Option<ShowStep>;
    fn goto(&mut self, slide: u32) -> Result<ShowStep, EngineError>;
    /// The current step `time_ms` after it began.
    fn frame(&self, time_ms: f64, scale: f64, cancel: &CancelToken) -> Result<Bitmap, EngineError>;
    fn custom_shows(&self) -> Vec<String>;
}

pub trait SlidesHandle: HandleBase {
    fn slide_count(&self) -> u32;
    fn slide_size(&self) -> SizePt;
    fn slide_info(&self, index: u32) -> Result<SlideInfo, EngineError>;
    fn render(&self, request: &SlideRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError>;
    fn links(&self, index: u32) -> Vec<LinkRegion>;
    fn text_runs(&self, index: u32) -> Vec<TextRun>;
    fn hit_test(&self, index: u32, point: PointPt) -> Option<Hit>;
    fn media(&self, index: u32) -> Vec<MediaItem>;
    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError>;
    fn outline(&self) -> Vec<OutlineItem>;
    fn show(&mut self) -> &mut dyn SlideShow;
}

/// Sheets are data: the app draws the grid.
pub trait SheetHandle: HandleBase {
    fn sheets(&self) -> &[SheetSummary];
    fn styles(&self) -> Vec<StyleRecord>;
    fn geometry(&self, sheet: u32) -> Result<SheetGeometry, EngineError>;
    /// Cells inside the range, capped by `max_cell_window`.
    fn window(&self, sheet: u32, range: CellRange) -> Result<Vec<CellView>, EngineError>;
    fn objects(&self, sheet: u32) -> Result<SheetObjects, EngineError>;
    fn cell_info(&self, sheet: u32, row: u32, col: u32) -> Result<CellInfo, EngineError>;
    /// The pixels of a chart or picture, `scale` device pixels per CSS px. What it does not cover is transparent.
    fn picture(
        &self,
        _sheet: u32,
        _picture: SheetPicture,
        _scale: f64,
        _cancel: &CancelToken,
    ) -> Result<Bitmap, EngineError> {
        Err(EngineError::UnsupportedOnPlatform { feature: "sheet.picture".into() })
    }
    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError>;
    fn outline(&self) -> Vec<OutlineItem>;
    /// Only where `capabilities().sheet.recalc` is true; off by default.
    fn recalc(&mut self, _sheet: Option<u32>, _cancel: &CancelToken) -> Result<(), EngineError> {
        Err(EngineError::UnsupportedOnPlatform { feature: "recalc".into() })
    }
}

/// Any open document.
pub enum EngineDocument {
    Word(Box<dyn WordHandle>),
    Pdf(Box<dyn PdfHandle>),
    Vector(Box<dyn VectorHandle>),
    Design(Box<dyn DesignHandle>),
    Slides(Box<dyn SlidesHandle>),
    Sheet(Box<dyn SheetHandle>),
}

impl EngineDocument {
    /// What every kind can answer.
    #[must_use]
    pub fn base(&self) -> &dyn HandleBase {
        match self {
            // A handle of one kind is a handle of any kind
            Self::Word(handle) => &**handle,
            Self::Pdf(handle) => &**handle,
            Self::Vector(handle) => &**handle,
            // Screens, slides and sheets alike
            Self::Design(handle) => &**handle,
            Self::Slides(handle) => &**handle,
            Self::Sheet(handle) => &**handle,
        }
    }
}
