//! Opens a file the way the app does, with the engine in this process.

use std::path::Path;

use vd_contracts::{
    Bitmap, CancelToken, CivilDateTime, DocumentEngine, EngineDocument, EngineError, EngineOpenRequest, FindHit,
    FindOptions, FontFile, HandleBase, LinkRegion, PageRenderRequest, PagedHandle, Secret, SheetHandle, SizePt,
    SlideRenderRequest, SlidesHandle, TextRun,
};
use vd_engine::RustEngine;
use vd_formats::{LimitsProfile, format_for_extension, limits_for};
use vd_platform::native::{PackFontProvider, StdFileSource};
use vd_platform::{FileSource, FontProvider};

/// An open document; the four paged kinds are used alike.
pub enum Document {
    Paged(Box<dyn Paged>),
    Slides(Box<dyn SlidesHandle>),
    Sheet(Box<dyn SheetHandle>),
}

/// What this tool asks of a Word, PDF, vector or design document.
pub trait Paged: HandleBase {
    fn page_count(&self) -> u32;
    fn text(&self) -> String;
    fn page_size(&self, index: u32) -> Result<SizePt, EngineError>;
    fn content(&self, index: u32) -> (Vec<TextRun>, Vec<LinkRegion>);
    fn render(&self, request: &PageRenderRequest) -> Result<Bitmap, EngineError>;
    fn find(&self, query: &str) -> Result<Vec<FindHit>, EngineError>;
}

/// A handle of any of the four kinds behind one type.
struct Pages<H: ?Sized>(Box<H>);

impl<H: PagedHandle + ?Sized> HandleBase for Pages<H> {
    fn kind(&self) -> vd_contracts::DocumentKind {
        self.0.kind()
    }

    fn info(&self) -> &vd_contracts::DocumentInfo {
        self.0.info()
    }

    fn warnings(&self) -> Vec<vd_contracts::Warning> {
        self.0.warnings()
    }

    fn missing_fonts(&self) -> Vec<String> {
        self.0.missing_fonts()
    }
}

impl<H: PagedHandle + ?Sized> Paged for Pages<H> {
    fn page_count(&self) -> u32 {
        self.0.page_count()
    }

    fn text(&self) -> String {
        self.0.text(None)
    }

    fn page_size(&self, index: u32) -> Result<SizePt, EngineError> {
        self.0.page_size(index)
    }

    fn content(&self, index: u32) -> (Vec<TextRun>, Vec<LinkRegion>) {
        (self.0.text_runs(index), self.0.links(index))
    }

    fn render(&self, request: &PageRenderRequest) -> Result<Bitmap, EngineError> {
        self.0.render(request, &CancelToken::default())
    }

    fn find(&self, query: &str) -> Result<Vec<FindHit>, EngineError> {
        self.0.find(query, &FindOptions::default(), &CancelToken::default())
    }
}

impl Document {
    /// What every kind can tell about itself.
    pub fn base(&self) -> &dyn HandleBase {
        // A handle of one kind is a handle of any kind
        // No case and no whole words, without a limit of its own
        match self {
            // Pages and slides are counted from 0
            Self::Paged(handle) => &**handle,
            Self::Slides(handle) => &**handle,
            Self::Sheet(handle) => &**handle,
        }
    }

    /// The text of the pages or slides; sheets are read cell by cell.
    pub fn text(&self) -> String {
        match self {
            // The engine joins the pages
            Self::Paged(handle) => handle.text(),
            Self::Slides(handle) => {
                // One line for each run of text, slide after slide
                let runs = (0..handle.slide_count()).map(|slide| handle.text_runs(slide));
                let slides = runs.map(|runs| runs.into_iter().map(|run| run.text).collect::<Vec<_>>().join("\n"));
                slides.collect::<Vec<_>>().join("\n")
            }
            Self::Sheet(_) => String::new(),
        }
    }

    /// One page or slide; `None` for a sheet, which the app draws itself.
    pub fn render(&self, index: u32, scale: f64) -> Result<Option<Bitmap>, EngineError> {
        // An index past the end is the engine's to refuse
        match self {
            Self::Paged(handle) => handle.render(&PageRenderRequest { page: index, scale }).map(Some),
            Self::Slides(handle) => {
                // Without a step the slide is drawn with everything on it
                let request = SlideRenderRequest { slide: index, scale, step: None };
                handle.render(&request, &CancelToken::default()).map(Some)
            }
            Self::Sheet(_) => Ok(None),
        }
    }

    /// Pages or slides; a sheet has none.
    pub fn count(&self) -> u32 {
        match self {
            // Counting lays out a Word document
            Self::Paged(handle) => handle.page_count(),
            Self::Slides(handle) => handle.slide_count(),
            Self::Sheet(_) => 0,
        }
    }

    /// Width and height in points; all slides of a file share one size.
    pub fn size(&self, index: u32) -> Result<SizePt, EngineError> {
        match self {
            Self::Paged(handle) => handle.page_size(index),
            // No slide has a size of its own
            Self::Slides(handle) => Ok(handle.slide_size()),
            Self::Sheet(_) => Ok(SizePt { w: 0.0, h: 0.0 }),
        }
    }

    /// The text of one page with its places, and its links.
    pub fn content(&self, index: u32) -> (Vec<TextRun>, Vec<LinkRegion>) {
        match self {
            Self::Paged(handle) => handle.content(index),
            // The same two questions, asked of another handle
            Self::Slides(handle) => (handle.text_runs(index), handle.links(index)),
            Self::Sheet(_) => (Vec::new(), Vec::new()),
        }
    }

    pub fn find(&self, query: &str) -> Result<Vec<FindHit>, EngineError> {
        let (options, cancel) = (FindOptions::default(), CancelToken::default());
        // Any case, parts of words too
        match self {
            Self::Paged(handle) => handle.find(query),
            Self::Slides(handle) => handle.find(query, &options, &cancel),
            Self::Sheet(handle) => handle.find(query, &options, &cancel),
        }
    }
}

/// The bundled fonts, read and checked. Without those of the system, so that every machine draws the same.
pub fn fonts() -> Result<Vec<FontFile>, EngineError> {
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    PackFontProvider::new(pack, Vec::new()).bundled_fonts()
}

/// An engine that knows these fonts, as each start of the app makes one.
pub fn engine(fonts: &[FontFile]) -> Result<RustEngine, EngineError> {
    let engine = RustEngine::new();
    engine.register_fonts(fonts)?;
    Ok(engine)
}

/// Opens `path` with the bundled fonts and the limits of the desktop app.
pub fn open(path: &Path, password: Option<&str>) -> Result<Document, EngineError> {
    open_with(&engine(&fonts()?)?, path, password)
}

/// The same with an engine that is there already.
pub fn open_with(engine: &RustEngine, path: &Path, password: Option<&str>) -> Result<Document, EngineError> {
    let (limits, cancel) = (limits_for(LimitsProfile::Desktop), CancelToken::default());
    let file = StdFileSource.describe(path)?;
    // The app asks before it opens a large file; here nobody says yes
    if file.size > limits.soft_file_bytes {
        return Err(EngineError::Cancelled);
    }
    let bytes = StdFileSource.read(&file, limits.max_file_bytes, &cancel)?.into();
    // Only a recalculation asks for the day, and this tool has none
    let today = CivilDateTime { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0 };
    let password = password.map(Secret::new);
    let opened = engine.open(EngineOpenRequest { name: file.name.clone(), bytes, password, limits, today }, &cancel);
    // Content nobody knows is named by the ending of the file, as the app does
    let by_name = format_for_extension(&file.name).map(|format| format.format.to_owned());
    // The app would ask again; no answer means that the user gave up
    let document = opened.map_err(|error| match error {
        EngineError::NeedsPassword | EngineError::WrongPassword => EngineError::Cancelled,
        EngineError::UnsupportedFormat { format, legacy } if format == "unknown" => {
            EngineError::UnsupportedFormat { format: by_name.unwrap_or(format), legacy }
        }
        other => other,
    })?;
    Ok(match document {
        EngineDocument::Word(handle) => Document::Paged(Box::new(Pages(handle))),
        EngineDocument::Pdf(handle) => Document::Paged(Box::new(Pages(handle))),
        EngineDocument::Vector(handle) => Document::Paged(Box::new(Pages(handle))),
        EngineDocument::Design(handle) => Document::Paged(Box::new(Pages(handle))),
        EngineDocument::Slides(handle) => Document::Slides(handle),
        EngineDocument::Sheet(handle) => Document::Sheet(handle),
    })
}
