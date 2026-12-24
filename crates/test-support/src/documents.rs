//! Scripted documents for the fake engine: blank pages, known text and known answers.
// Ported: $SRC packages/core/src/testing/fakes.ts (fakeWord, fakePdf, fakeVector, fakeDesign, fakeSlides, fakeShow,
// fakeSheet, scriptedWord)

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use vd_contracts::{
    AreaRenderRequest, Bitmap, Borders, CancelToken, CellAlign, CellFont, CellInfo, CellRange, CellView, DesignHandle,
    DocumentInfo, DocumentKind, EngineDocument, EngineError, FindHit, FindOptions, Freeze, HandleBase, Hit, LinkRegion,
    LinkTarget, MediaItem, OutlineItem, OutlineKind, OutlineTarget, PageRect, PageRenderRequest, PagedHandle,
    PdfHandle, PdfView, PointPt, Pos, RectPt, SheetGeometry, SheetHandle, SheetObjects, SheetPicture, SheetSummary,
    SheetVisibility, ShowStartOptions, ShowStep, SizePt, SlideInfo, SlideRenderRequest, SlideShow, SlidesHandle,
    StyleRecord, TextRun, VectorHandle, Warning, WarningCode, WordHandle, WordView,
};
use vd_doc_rules::find::find_in_text;

/// A white bitmap; tests check its size.
#[must_use]
pub fn blank_bitmap(w: f64, h: f64, scale: f64) -> Bitmap {
    let side = |points: f64| (points * scale).ceil() as u32;
    let (width, height) = (side(w), side(h));
    Bitmap { width, height, rgba: vec![255; width as usize * height as usize * 4].into() }
}

type OnRender = Arc<dyn Fn(u32, &CancelToken) -> Result<(), EngineError> + Send + Sync>;
type OnText = Arc<dyn Fn(u32) + Send + Sync>;
type OnWindow = Arc<dyn Fn(u32, CellRange) -> Result<(), EngineError> + Send + Sync>;
type OnRecalc = Arc<dyn Fn(&CancelToken) -> Result<(), EngineError> + Send + Sync>;
type OnFind = Arc<dyn Fn(&str, &CancelToken) -> Result<(), EngineError> + Send + Sync>;

/// What a paged fake was told, readable after the handle was given away.
#[derive(Clone, Default)]
pub struct Recorded {
    rendered: Arc<Mutex<Vec<u32>>>,
    papers: Arc<Mutex<Vec<PdfView>>>,
    word_views: Arc<Mutex<Vec<WordView>>>,
    closed: Arc<Mutex<u32>>,
}

/// Warnings a test may change while the handle is open, as when a real one lays out.
pub type LiveWarnings = Arc<Mutex<Vec<Warning>>>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Recorded {
    /// The pages `render` was called for, in order.
    #[must_use]
    pub fn rendered(&self) -> Vec<u32> {
        lock(&self.rendered).clone()
    }

    /// Every `set_view` of a PDF, vector or design handle.
    #[must_use]
    pub fn papers(&self) -> Vec<PdfView> {
        lock(&self.papers).clone()
    }

    /// Every `set_view` of a Word handle.
    #[must_use]
    pub fn word_views(&self) -> Vec<WordView> {
        lock(&self.word_views).clone()
    }

    /// How many handles were dropped.
    #[must_use]
    pub fn closed(&self) -> u32 {
        *lock(&self.closed)
    }
}

/// A paged document of any of the four kinds.
#[derive(Clone)]
pub struct FakePaged {
    pub info: DocumentInfo,
    pub size: SizePt,
    /// Of the first pages, when they differ from `size`.
    pub sizes: Vec<SizePt>,
    pub warnings: LiveWarnings,
    pub missing_fonts: Vec<String>,
    /// The lines of each page; its length is the page count.
    pub pages: Vec<Vec<String>>,
    pub outline: Vec<OutlineItem>,
    /// Links of the first page.
    pub links: Vec<LinkRegion>,
    pub recorded: Recorded,
    /// The picture every render gives, made once, so that drawing takes no memory of its own.
    pub picture: Option<Bitmap>,
    /// What `set_view` of a Word document answers when it cannot be laid out that way. May change while it is open.
    pub view_error: Arc<Mutex<Option<EngineError>>>,
    on_render: Option<OnRender>,
    on_text: Option<OnText>,
    on_find: Option<OnFind>,
}

fn info(kind: DocumentKind, format: &str) -> DocumentInfo {
    DocumentInfo { kind, source_format: format.into(), encrypted: false, title: None, author: None }
}

fn entry(title: &str, level: u32, kind: OutlineKind, index: u32, children: Vec<OutlineItem>) -> OutlineItem {
    OutlineItem { title: title.into(), level, target: OutlineTarget { kind, index }, children }
}

impl FakePaged {
    fn new(info: DocumentInfo, size: SizePt, pages: Vec<Vec<String>>, outline: Vec<OutlineItem>) -> Self {
        Self {
            // What the kind says about itself
            info,
            size,
            sizes: Vec::new(),
            pages,
            outline,
            // Nothing to report and nothing to follow
            warnings: LiveWarnings::default(),
            missing_fonts: Vec::new(),
            links: Vec::new(),
            recorded: Recorded::default(),
            picture: None,
            view_error: Arc::default(),
            // No script until a test sets one
            on_render: None,
            on_text: None,
            on_find: None,
        }
    }

    /// `fakeWord`: blank letter pages "page N" and one heading.
    #[must_use]
    pub fn word(pages: u32) -> Self {
        Self::scripted_word((0..pages).map(|page| vec![format!("page {page}")]).collect())
    }

    /// `scriptedWord`: page `p` holds the lines `pages[p]`.
    #[must_use]
    pub fn scripted_word(pages: Vec<Vec<String>>) -> Self {
        let outline = vec![entry("Intro", 1, OutlineKind::Page, 0, Vec::new())];
        Self::new(info(DocumentKind::Word, "docx"), SizePt { w: 612.0, h: 792.0 }, pages, outline)
    }

    /// `fakePdf`: A4 pages with one web link on the first.
    #[must_use]
    pub fn pdf(pages: u32) -> Self {
        let lines = (0..pages).map(|page| vec![format!("page {page}")]).collect();
        let outline = vec![entry("Bookmark", 1, OutlineKind::Page, 1, Vec::new())];
        let mut fake = Self::new(info(DocumentKind::Pdf, "pdf"), SizePt { w: 595.0, h: 842.0 }, lines, outline);
        // The one link every link test follows
        let target = LinkTarget::Url { url: "https://example.org/".into() };
        fake.links = vec![LinkRegion { rect: RectPt { x: 10.0, y: 10.0, w: 40.0, h: 12.0 }, target }];
        fake
    }

    /// `fakeVector`: square artboards "board N".
    #[must_use]
    pub fn vector(boards: u32) -> Self {
        let lines = (0..boards).map(|board| vec![format!("board {board}")]).collect();
        let artboard = |i: u32| entry(&format!("Artboard {}", i + 1), 1, OutlineKind::Page, i, Vec::new());
        // One outline entry per board
        let outline = (0..boards).map(artboard).collect();
        Self::new(info(DocumentKind::Vector, "vectorcraft"), SizePt { w: 800.0, h: 800.0 }, lines, outline)
    }

    /// `fakeDesign`: phone-sized screens "screen N".
    #[must_use]
    pub fn design(screens: u32) -> Self {
        let lines = (0..screens).map(|screen| vec![format!("screen {screen}")]).collect();
        let names = ["Home", "Detail"].iter().zip(0..);
        // One design page with its two screens
        let children = names.map(|(name, i)| entry(name, 2, OutlineKind::Page, i, Vec::new())).collect();
        let outline = vec![entry("Page 1", 1, OutlineKind::Page, 0, children)];
        Self::new(info(DocumentKind::Design, "figcraft"), SizePt { w: 390.0, h: 844.0 }, lines, outline)
    }

    /// Pages of several sizes.
    #[must_use]
    pub fn with_sizes(mut self, sizes: Vec<SizePt>) -> Self {
        self.sizes = sizes;
        self
    }

    /// Runs in every `render` before the bitmap is made: to block, fail or panic.
    #[must_use]
    pub fn on_render(
        mut self,
        run: impl Fn(u32, &CancelToken) -> Result<(), EngineError> + Send + Sync + 'static,
    ) -> Self {
        self.on_render = Some(Arc::new(run));
        self
    }

    /// Runs in every `text_runs`, to count or block.
    #[must_use]
    pub fn on_text(mut self, run: impl Fn(u32) + Send + Sync + 'static) -> Self {
        self.on_text = Some(Arc::new(run));
        self
    }

    /// Runs in every `find` before the answer is made.
    #[must_use]
    pub fn on_find(
        mut self,
        run: impl Fn(&str, &CancelToken) -> Result<(), EngineError> + Send + Sync + 'static,
    ) -> Self {
        self.on_find = Some(Arc::new(run));
        self
    }

    /// The engine document of its kind.
    #[must_use]
    pub fn open(&self) -> EngineDocument {
        // A copy that shares `recorded`, so the test still sees what the handle was told
        let handle = Box::new(Paged(self.clone()));
        match self.info.kind {
            // The two kinds that are not paged never get here: no constructor makes them
            DocumentKind::Pdf => EngineDocument::Pdf(handle),
            DocumentKind::Vector => EngineDocument::Vector(handle),
            DocumentKind::Design => EngineDocument::Design(handle),
            _ => EngineDocument::Word(handle),
        }
    }
}

struct Paged(FakePaged);

impl Drop for Paged {
    fn drop(&mut self) {
        *lock(&self.0.recorded.closed) += 1;
    }
}

impl Paged {
    fn page(&self, index: u32) -> Result<&Vec<String>, EngineError> {
        self.0.pages.get(index as usize).ok_or_else(|| EngineError::NotFound { what: "page".into() })
    }
}

impl HandleBase for Paged {
    fn kind(&self) -> DocumentKind {
        self.0.info.kind
    }

    fn info(&self) -> &DocumentInfo {
        &self.0.info
    }

    fn warnings(&self) -> Vec<Warning> {
        lock(&self.0.warnings).clone()
    }

    fn missing_fonts(&self) -> Vec<String> {
        self.0.missing_fonts.clone()
    }
}

/// `textLines`: one run per line, 16 pt apart, 6 pt per UTF-16 unit.
fn text_line(row: usize, text: &str) -> TextRun {
    // Offsets count UTF-16 units, and there is one edge more than characters
    let units = text.encode_utf16().count();
    let edges_pt = (0..=units).map(|i| 72.0 + i as f64 * 6.0).collect();
    let rect = RectPt { x: 72.0, y: 72.0 + row as f64 * 16.0, w: units as f64 * 6.0, h: 12.0 };
    TextRun { rect, text: text.to_owned(), edges_pt, turn: None }
}

impl PagedHandle for Paged {
    fn page_count(&self) -> u32 {
        self.0.pages.len() as u32
    }

    fn page_size(&self, index: u32) -> Result<SizePt, EngineError> {
        // The usual size unless this page has its own
        self.page(index).map(|_| self.0.sizes.get(index as usize).copied().unwrap_or(self.0.size))
    }

    fn render(&self, request: &PageRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.page(request.page)?;
        lock(&self.0.recorded.rendered).push(request.page);
        // The script first: it may block, fail or panic
        if let Some(run) = &self.0.on_render {
            run(request.page, cancel)?;
        }
        // The picture of the test, or a blank page of the right size
        let blank = || blank_bitmap(self.0.size.w, self.0.size.h, request.scale);
        Ok(self.0.picture.clone().unwrap_or_else(blank))
    }

    fn render_area(&self, request: &AreaRenderRequest, _cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.page(request.page)?;
        Ok(blank_bitmap(request.area.w, request.area.h, request.scale))
    }

    fn hit_test(&self, page: u32, point: PointPt) -> Option<Hit> {
        // Only a point on a link hits anything
        let inside = |r: &RectPt| point.x >= r.x && point.x <= r.x + r.w && point.y >= r.y && point.y <= r.y + r.h;
        let link = self.links(page).into_iter().find(|link| inside(&link.rect))?;
        Some(Hit { link: Some(link), ..Hit::default() })
    }

    fn selection_rects(&self, from: Pos, to: Pos) -> Vec<PageRect> {
        let w = f64::from(to.offset.saturating_sub(from.offset)) * 6.0;
        vec![PageRect { page: from.page, rect: RectPt { x: 72.0, y: 72.0, w, h: 14.0 } }]
    }

    fn text_runs(&self, page: u32) -> Vec<TextRun> {
        // The script first: it may block
        if let Some(run) = &self.0.on_text {
            run(page);
        }
        let lines = self.page(page).map(|lines| lines.as_slice()).unwrap_or_default();
        lines.iter().enumerate().map(|(row, text)| text_line(row, text)).collect()
    }

    fn text(&self, range: Option<(Pos, Pos)>) -> String {
        // The range is named, so a test sees that it arrived
        match range {
            Some((from, to)) => format!("range {}-{}", from.offset, to.offset),
            None => self.0.pages.concat().join("\n"),
        }
    }

    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        if let Some(run) = &self.0.on_find {
            run(query, cancel)?;
        }
        let width = query.encode_utf16().count();
        let mut hits = Vec::new();
        // `findInPages`: every line on its own, so a match never spans two
        for (index, lines) in self.0.pages.iter().enumerate() {
            for (row, line) in lines.iter().enumerate() {
                let units: Vec<u16> = line.encode_utf16().collect();
                for at in find_in_text(line, query, options) {
                    // On the line's baseline, as wide as the query
                    let (x, y) = (72.0 + at as f64 * 6.0, 72.0 + row as f64 * 16.0);
                    let rect = RectPt { x, y, w: width as f64 * 6.0, h: 12.0 };
                    let text = String::from_utf16_lossy(&units[at..(at + width).min(units.len())]);
                    hits.push(FindHit::Paged { index: index as u32, rect, text });
                }
            }
        }
        // The cap of the caller, as the readers apply it
        hits.truncate(options.max_results.unwrap_or(u32::MAX) as usize);
        Ok(hits)
    }

    fn outline(&self) -> Vec<OutlineItem> {
        self.0.outline.clone()
    }

    fn links(&self, page: u32) -> Vec<LinkRegion> {
        if page == 0 { self.0.links.clone() } else { Vec::new() }
    }
}

impl WordHandle for Paged {
    fn set_view(&mut self, view: WordView) -> Result<(), EngineError> {
        lock(&self.0.recorded.word_views).push(view);
        lock(&self.0.view_error).clone().map_or(Ok(()), Err)
    }
}

macro_rules! paper {
    ($($handle:ident),+) => {
        $(impl $handle for Paged {
            fn set_view(&mut self, view: PdfView) {
                lock(&self.0.recorded.papers).push(view);
            }
        })+
    };
}

paper!(PdfHandle, VectorHandle, DesignHandle);

/// `fakeSlides`: titled 4:3 slides with notes.
pub struct FakeSlides {
    info: DocumentInfo,
    show: FakeShow,
    pub warnings: LiveWarnings,
    pub media: Vec<MediaItem>,
    pub text: Vec<Vec<String>>,
    pub links: Vec<LinkRegion>,
    /// Slides that cannot be read.
    pub broken: Vec<u32>,
}

type OnNext = Box<dyn Fn() + Send + Sync>;
type OnFrame = Box<dyn Fn(f64) -> Result<(), EngineError> + Send + Sync>;

impl FakeSlides {
    /// `hidden` slides are skipped by the show; `clicks` gives a slide its click steps.
    #[must_use]
    pub fn new(count: u32, hidden: &[u32], clicks: &[(u32, u32)]) -> Self {
        // Numbered from 1, as a reader counts
        let slide = |i: u32| SlideInfo {
            title: Some(format!("Slide {}", i + 1)),
            hidden: hidden.contains(&i),
            notes: Some(format!("notes {}", i + 1)),
            // A slide without an entry is complete at once
            click_steps: clicks.iter().find(|(at, _)| *at == i).map_or(0, |(_, steps)| *steps),
            ..SlideInfo::default()
        };
        // Not started: `current` is empty until `start`
        let show = FakeShow {
            infos: (0..count).map(slide).collect(),
            order: Vec::new(),
            at: 0,
            click: 0,
            on: false,
            ..FakeShow::default()
        };
        // Nothing to warn of, no media and no text, until the test puts some in
        let info = info(DocumentKind::Slides, "pptx");
        Self {
            info,
            show,
            warnings: LiveWarnings::default(),
            media: Vec::new(),
            text: Vec::new(),
            links: Vec::new(),
            broken: Vec::new(),
        }
    }

    /// Slides with these properties and lines of text.
    #[must_use]
    pub fn scripted(slides: Vec<(SlideInfo, Vec<String>)>) -> Self {
        let mut deck = Self::new(0, &[], &[]);
        (deck.show.infos, deck.text) = slides.into_iter().unzip();
        deck
    }

    /// The animation of a slide, and the time after which the file moves on from it.
    #[must_use]
    pub fn timed(mut self, slide: u32, duration_ms: f64, auto_advance_ms: Option<f64>) -> Self {
        self.show.timings.push((slide, duration_ms, auto_advance_ms));
        self
    }

    /// Runs in every `next`, to count or block.
    #[must_use]
    pub fn on_next(mut self, run: impl Fn() + Send + Sync + 'static) -> Self {
        self.show.on_next = Some(Box::new(run));
        self
    }

    /// Runs in every `frame` with the time it was asked for: to record or fail.
    #[must_use]
    pub fn on_frame(mut self, run: impl Fn(f64) -> Result<(), EngineError> + Send + Sync + 'static) -> Self {
        self.show.on_frame = Some(Box::new(run));
        self
    }

    #[must_use]
    pub fn open(self) -> EngineDocument {
        EngineDocument::Slides(Box::new(self))
    }
}

impl HandleBase for FakeSlides {
    fn kind(&self) -> DocumentKind {
        DocumentKind::Slides
    }

    fn info(&self) -> &DocumentInfo {
        &self.info
    }

    fn warnings(&self) -> Vec<Warning> {
        lock(&self.warnings).clone()
    }

    fn missing_fonts(&self) -> Vec<String> {
        Vec::new()
    }
}

impl SlidesHandle for FakeSlides {
    fn slide_count(&self) -> u32 {
        self.show.infos.len() as u32
    }

    fn slide_size(&self) -> SizePt {
        SizePt { w: 720.0, h: 540.0 }
    }

    fn slide_info(&self, index: u32) -> Result<SlideInfo, EngineError> {
        // As with a slide whose part of the file is damaged
        if self.broken.contains(&index) {
            return Err(EngineError::CorruptDocument { reason: "slide".into() });
        }
        self.show.infos.get(index as usize).cloned().ok_or_else(|| EngineError::NotFound { what: "slide".into() })
    }

    fn render(&self, request: &SlideRenderRequest, _cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.slide_info(request.slide)?;
        let mut picture = blank_bitmap(720.0, 540.0, request.scale);
        // A step in its first byte, so that a test can tell it from the built slide
        if let Some(step) = request.step {
            picture.rgba = picture.rgba.iter().enumerate().map(|(i, b)| if i == 0 { step as u8 } else { *b }).collect();
        }
        Ok(picture)
    }

    fn links(&self, index: u32) -> Vec<LinkRegion> {
        if index == 0 { self.links.clone() } else { Vec::new() }
    }

    fn text_runs(&self, index: u32) -> Vec<TextRun> {
        let lines = self.text.get(index as usize).map(Vec::as_slice).unwrap_or_default();
        lines.iter().enumerate().map(|(row, text)| text_line(row, text)).collect()
    }

    fn hit_test(&self, index: u32, point: PointPt) -> Option<Hit> {
        // One shape in the left half of each slide, numbered like the slide
        let on_shape = self.slide_info(index).is_ok() && point.x < 360.0;
        on_shape.then(|| Hit { pos: None, link: None, shape_id: Some(index + 1) })
    }

    fn media(&self, index: u32) -> Vec<MediaItem> {
        if index == 0 { self.media.clone() } else { Vec::new() }
    }

    fn find(&self, query: &str, _options: &FindOptions, _cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        // The lines that hold the query, each as a whole
        let hits = (0..self.slide_count()).flat_map(|index| {
            let runs = self.text_runs(index).into_iter().filter(|run| run.text.contains(query));
            runs.map(move |run| FindHit::Paged { index, rect: run.rect, text: run.text })
        });
        Ok(hits.collect())
    }

    fn outline(&self) -> Vec<OutlineItem> {
        // One entry per slide, by its title
        let titles = self.show.infos.iter().map(|info| info.title.as_deref().unwrap_or_default());
        titles.zip(0..).map(|(title, index)| entry(title, 1, OutlineKind::Slide, index, Vec::new())).collect()
    }

    fn show(&mut self) -> &mut dyn SlideShow {
        &mut self.show
    }
}

/// `fakeShow`: hidden slides skipped, clicks counted.
#[derive(Default)]
struct FakeShow {
    infos: Vec<SlideInfo>,
    /// The slides that play, in order.
    order: Vec<u32>,
    at: usize,
    click: u32,
    on: bool,
    timings: Vec<(u32, f64, Option<f64>)>,
    on_next: Option<OnNext>,
    on_frame: Option<OnFrame>,
}

impl FakeShow {
    fn step(&self) -> ShowStep {
        let slide = self.order.get(self.at).copied().unwrap_or(0);
        let clicks = self.infos.get(slide as usize).map_or(0, |info| info.click_steps);
        // Still and without timings, unless the test said otherwise
        let timing = self.timings.iter().find(|(at, ..)| *at == slide);
        let (duration_ms, auto_advance_ms) = timing.map_or((0.0, None), |(_, duration, auto)| (*duration, *auto));
        ShowStep { slide, click: self.click, clicks, transition: None, duration_ms, auto_advance_ms }
    }
}

impl SlideShow for FakeShow {
    fn start(&mut self, options: &ShowStartOptions) -> Result<ShowStep, EngineError> {
        // The play order without the hidden slides, unless they are asked for
        let plays = |i: &u32| options.show_hidden || !self.infos[*i as usize].hidden;
        self.order = (0..self.infos.len() as u32).filter(plays).collect();
        // The first playable slide at or after the one asked for
        let from = options.from_slide.unwrap_or(0);
        self.at = self.order.iter().position(|slide| *slide >= from).unwrap_or(0);
        self.click = 0;
        self.on = true;
        Ok(self.step())
    }

    fn current(&self) -> Option<ShowStep> {
        self.on.then(|| self.step())
    }

    fn next(&mut self) -> Option<ShowStep> {
        if let Some(run) = &self.on_next {
            run();
        }
        // Clicks of this slide first, then the next slide, then the end
        if self.click < self.step().clicks {
            self.click += 1;
        } else if self.at + 1 < self.order.len() {
            self.at += 1;
            // The next slide begins before its first click
            self.click = 0;
        } else {
            self.on = false;
        }
        self.current()
    }

    fn previous(&mut self) -> Option<ShowStep> {
        // Back one click, or to the last click of the slide before
        if self.click > 0 {
            self.click -= 1;
        } else if self.at > 0 {
            self.at -= 1;
            // `step` reads the slide that `at` names now
            self.click = self.step().clicks;
        }
        self.current()
    }

    fn goto(&mut self, slide: u32) -> Result<ShowStep, EngineError> {
        self.at = self.order.iter().position(|s| *s == slide).unwrap_or(0);
        self.click = 0;
        Ok(self.step())
    }

    fn frame(&self, time_ms: f64, scale: f64, _cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.on_frame.as_ref().map_or(Ok(()), |run| run(time_ms))?;
        Ok(blank_bitmap(720.0, 540.0, scale))
    }

    fn custom_shows(&self) -> Vec<String> {
        vec!["Short".into()]
    }
}

/// `fakeSheet`: two tabs, one hidden, and a block of 4 × 3 cells.
#[derive(Clone)]
pub struct FakeSheet {
    info: DocumentInfo,
    sheets: Vec<SheetSummary>,
    pub warnings: LiveWarnings,
    pub hidden_rows: Vec<u32>,
    pub hidden_cols: Vec<u32>,
    /// The text of every cell, tab by tab and row by row, instead of the small block.
    pub cells: Option<Vec<Vec<Vec<String>>>>,
    pub col_widths: Vec<f32>,
    pub objects: SheetObjects,
    pub recalculated: Arc<Mutex<Vec<Option<u32>>>>,
    /// Rows and columns of a sheet of another size: each window then holds one cell, its first, with the text `r<row>`.
    pub used: Option<(u32, u32)>,
    /// Sheets after the first are damaged, which is found out when their sizes are read.
    pub is_damaged: bool,
    /// Windows are answered backwards and with a cell that was not asked for.
    pub is_wild: bool,
    /// The windows that were read, in order, and the sheets whose sizes were.
    pub windows: Arc<Mutex<Vec<(u32, CellRange)>>>,
    pub sized: Arc<Mutex<Vec<u32>>>,
    /// The charts and pictures that were drawn, and their scales.
    pub pictures: Arc<Mutex<Vec<(SheetPicture, f64)>>>,
    /// A sheet that looks as the test wants: styles, merges, rules.
    pub drawn: Option<DrawnSheet>,
    /// None of them can be drawn.
    pub is_picture_damaged: bool,
    on_window: Option<OnWindow>,
    on_recalc: Option<OnRecalc>,
}

/// How one sheet looks.
#[derive(Clone)]
pub struct DrawnSheet {
    pub geometry: SheetGeometry,
    pub styles: Vec<StyleRecord>,
    pub cell: Arc<dyn Fn(u32, u32) -> Option<CellView> + Send + Sync>,
}

impl Default for FakeSheet {
    fn default() -> Self {
        // Two tabs, so the hidden one can be told from the visible one
        let tab = |name: &str, visibility| SheetSummary { name: name.into(), visibility, tab_color: None };
        Self {
            info: info(DocumentKind::Sheet, "xlsx"),
            // The widths are empty: every column has the default width
            sheets: vec![tab("Summary", SheetVisibility::Visible), tab("Archive", SheetVisibility::Hidden)],
            warnings: LiveWarnings::default(),
            hidden_rows: Vec::new(),
            hidden_cols: Vec::new(),
            cells: None,
            col_widths: Vec::new(),
            objects: SheetObjects::default(),
            recalculated: Arc::default(),
            // The small block, undamaged
            used: None,
            is_damaged: false,
            is_wild: false,
            windows: Arc::default(),
            sized: Arc::default(),
            pictures: Arc::default(),
            is_picture_damaged: false,
            drawn: None,
            // No script until a test sets one
            on_window: None,
            on_recalc: None,
        }
    }
}

/// Header "Item/Q1/Q2", then rows of a label and two numbers; every other cell is empty.
fn cell_text(row: u32, col: u32) -> String {
    match (row, col) {
        // The header, the labels, the numbers
        (0, 0..=2) => ["Item", "Q1", "Q2"][col as usize].into(),
        (1..=3, 0) => format!("Row {row}"),
        (1..=3, 1..=2) => (row * 10 + col).to_string(),
        _ => String::new(),
    }
}

impl FakeSheet {
    /// A sheet of this size, for scrolling.
    #[must_use]
    pub fn sized(rows: u32, cols: u32) -> Self {
        Self { used: Some((rows, cols)), ..Self::default() }
    }

    /// Tabs with these names and cells.
    #[must_use]
    pub fn scripted(tabs: &[(&str, SheetVisibility, &[&[&str]])]) -> Self {
        // The tabs as the engine lists them
        let summary = |(name, visibility, _): &(&str, SheetVisibility, &[&[&str]])| SheetSummary {
            name: (*name).into(),
            visibility: *visibility,
            tab_color: None,
        };
        // Owned copies, because a handle outlives the test's literals
        let rows = |rows: &[&[&str]]| rows.iter().map(|row| row.iter().map(|cell| (*cell).into()).collect()).collect();
        let cells = Some(tabs.iter().map(|(.., cells)| rows(cells)).collect());
        Self { sheets: tabs.iter().map(summary).collect(), cells, ..Self::default() }
    }

    fn tab(&self, sheet: u32) -> Option<&Vec<Vec<String>>> {
        self.cells.as_ref()?.get(sheet as usize)
    }

    /// Runs in every `window` before the answer is made: to block or fail.
    #[must_use]
    pub fn on_window(
        mut self,
        run: impl Fn(u32, CellRange) -> Result<(), EngineError> + Send + Sync + 'static,
    ) -> Self {
        self.on_window = Some(Arc::new(run));
        self
    }

    /// Runs in every `recalc`.
    #[must_use]
    pub fn on_recalc(mut self, run: impl Fn(&CancelToken) -> Result<(), EngineError> + Send + Sync + 'static) -> Self {
        self.on_recalc = Some(Arc::new(run));
        self
    }

    #[must_use]
    pub fn open(self) -> EngineDocument {
        EngineDocument::Sheet(Box::new(self))
    }
}

impl HandleBase for FakeSheet {
    fn kind(&self) -> DocumentKind {
        DocumentKind::Sheet
    }

    fn info(&self) -> &DocumentInfo {
        &self.info
    }

    fn warnings(&self) -> Vec<Warning> {
        lock(&self.warnings).clone()
    }

    fn missing_fonts(&self) -> Vec<String> {
        Vec::new()
    }
}

impl SheetHandle for FakeSheet {
    fn sheets(&self) -> &[SheetSummary] {
        &self.sheets
    }

    fn styles(&self) -> Vec<StyleRecord> {
        if let Some(drawn) = &self.drawn {
            return drawn.styles.clone();
        }
        // The one style of every cell
        let font = CellFont {
            name: "Carlito".into(),
            size: 11.0,
            bold: false,
            italic: false,
            underline: "none".into(),
            strike: false,
            color: "#000000".into(),
        };
        // Excel's defaults
        let (h, v) = ("general".into(), "bottom".into());
        let align = CellAlign { h, v, wrap: false, shrink: false, indent: 0.0, rotation: 0.0 };
        vec![StyleRecord { font, fill: None, borders: Borders::default(), align, num_fmt: "General".into() }]
    }

    fn geometry(&self, sheet: u32) -> Result<SheetGeometry, EngineError> {
        lock(&self.sized).push(sheet);
        if let Some(drawn) = &self.drawn {
            return Ok(drawn.geometry.clone());
        }
        if self.is_damaged && sheet > 0 {
            *lock(&self.warnings) = vec![Warning { code: WarningCode::SheetSkipped, count: 1 + sheet }];
        }
        // The size follows from the cells that the test wrote
        let scripted = self.tab(sheet).map(|rows| {
            let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
            (rows.len() as u32, cols as u32)
        });
        let (used_rows, used_cols) = scripted.or(self.used).unwrap_or((4, 3));
        // Default sizes, one frozen row, the used block of 4 × 3
        Ok(SheetGeometry {
            col_widths_css: self.col_widths.clone(),
            row_heights_css: Vec::new(),
            default_col_width_css: 64.0,
            default_row_height_css: 20.0,
            hidden_cols: self.hidden_cols.clone(),
            hidden_rows: self.hidden_rows.clone(),
            freeze: Some(Freeze { rows: 1, cols: 0 }),
            // No merged cells
            merges: Vec::new(),
            // The view settings of a new workbook
            show_gridlines: true,
            show_headings: true,
            right_to_left: false,
            zoom: 1.0,
            used_rows,
            used_cols,
        })
    }

    fn window(&self, sheet: u32, range: CellRange) -> Result<Vec<CellView>, EngineError> {
        lock(&self.windows).push((sheet, range));
        // The script first: it may block or fail
        if let Some(run) = &self.on_window {
            run(sheet, range)?;
        }
        // Every cell of the sheet comes from the test
        if let Some(drawn) = &self.drawn {
            let cols = move |row| (range.first_col..=range.last_col).map(move |col| (row, col));
            let places = (range.first_row..=range.last_row).flat_map(cols);
            return Ok(places.filter_map(|(row, col)| (drawn.cell)(row, col)).collect());
        }
        let cell = |row, col, text, numeric| CellView {
            row,
            col,
            text,
            numeric,
            color: None,
            style_id: 0,
            cf: None,
            error: None,
        };
        // A large sheet: enough to see which windows are held
        if self.used.is_some() {
            return Ok(vec![cell(range.first_row, range.first_col, format!("r{}", range.first_row), false)]);
        }
        // Written by the test: the cells that are there, inside the range
        if let Some(rows) = self.tab(sheet) {
            let inside = |row: u32, col: u32| {
                (range.first_row..=range.last_row).contains(&row) && (range.first_col..=range.last_col).contains(&col)
            };
            let all =
                (0..).zip(rows).flat_map(|(row, cells)| (0..).zip(cells).map(move |(col, text)| (row, col, text)));
            let shown = all.filter(|(row, col, _)| inside(*row, *col));
            return Ok(shown.map(|(row, col, text)| cell(row, col, text.clone(), false)).collect());
        }
        let mut cells = Vec::new();
        // The cells of the block inside the range
        for row in range.first_row..=range.last_row.min(3) {
            for col in range.first_col..=range.last_col.min(2) {
                // Numbers everywhere but in the header and the labels
                cells.push(cell(row, col, cell_text(row, col), row > 0 && col > 0));
            }
        }
        if self.is_wild {
            cells.push(cell(100, 1, "9".into(), true));
            cells.reverse();
        }
        Ok(cells)
    }

    fn objects(&self, _sheet: u32) -> Result<SheetObjects, EngineError> {
        Ok(self.objects.clone())
    }

    fn cell_info(&self, _sheet: u32, row: u32, col: u32) -> Result<CellInfo, EngineError> {
        let text = cell_text(row, col);
        let formula = (row > 0 && col > 0).then(|| format!("={row}*10+{col}"));
        Ok(CellInfo { formula, raw: text.clone(), text, note: None })
    }

    /// Red all over, in the size of the object.
    fn picture(
        &self,
        _sheet: u32,
        picture: SheetPicture,
        scale: f64,
        _cancel: &CancelToken,
    ) -> Result<Bitmap, EngineError> {
        // For the test to count
        lock(&self.pictures).push((picture, scale));
        if self.is_picture_damaged {
            return Err(EngineError::OutOfMemory);
        }
        let rect = match picture {
            SheetPicture::Chart(at) => self.objects.charts.get(at as usize).map(|chart| chart.rect),
            SheetPicture::Image(at) => self.objects.images.get(at as usize).map(|image| image.rect),
        };
        let rect = rect.ok_or_else(|| EngineError::Validation { field: "picture".into() })?;
        // Rounded up, as the engine does it
        let (width, height) = ((rect.w * scale).ceil() as u32, (rect.h * scale).ceil() as u32);
        let rgba = [255, 0, 0, 255].repeat((width * height) as usize).into();
        Ok(Bitmap { width, height, rgba })
    }

    fn find(&self, query: &str, _options: &FindOptions, _cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        // Written by the test: every cell that holds the query
        if let Some(tabs) = &self.cells {
            let mut hits = Vec::new();
            for (sheet, rows) in (0..).zip(tabs) {
                // Row by row, as the engine does it
                for (row, cells) in (0..).zip(rows) {
                    let named = (0..).zip(cells).filter(|(_, text)| text.contains(query));
                    hits.extend(named.map(|(col, text)| FindHit::Cell { sheet, row, col, text: text.clone() }));
                }
            }
            return Ok(hits);
        }
        // "Q1" is the header cell, "Row" the label of each data row
        let hit = |row: u32, col: u32| FindHit::Cell { sheet: 0, row, col, text: cell_text(row, col) };
        Ok(match query {
            "Q1" => vec![hit(0, 1)],
            "Row" => (1..=3).map(|row| hit(row, 0)).collect(),
            _ => Vec::new(),
        })
    }

    fn outline(&self) -> Vec<OutlineItem> {
        vec![entry("Summary", 1, OutlineKind::Sheet, 0, Vec::new())]
    }

    fn recalc(&mut self, sheet: Option<u32>, cancel: &CancelToken) -> Result<(), EngineError> {
        lock(&self.recalculated).push(sheet);
        self.on_recalc.as_ref().map_or(Ok(()), |run| run(cancel))
    }
}
