//! The `VectorHandle`: artboard sizes, bitmaps (whole artboard and tiles), text runs, hit testing, selection, find and
//! the artboard outline. An artboard is lowered on first use (a few are kept) and rasterised per call by the PDF
//! engine's display-list rasteriser. One that fails to lower is shown blank with a warning.
// Ported: $SRC packages/engine-ts/src/vector/handle.ts
// Engine: $VECTORCRAFT render (artboard export), doc::Artboard

use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use indexmap::IndexSet;
use vd_contracts::{
    AreaRenderRequest, Bitmap, CancelToken, DocumentInfo, DocumentKind, EngineError, FindHit, FindOptions, HandleBase,
    Hit, LinkRegion, OpenLimits, OutlineItem, OutlineKind, OutlineTarget, PageRect, PageRenderRequest, PagedHandle,
    PaperTheme, PdfView, PointPt, Pos, RectPt, SizePt, TextRun, VectorHandle, Warning, WarningCode,
};
use vd_doc_rules::find::{find_in_text, is_js_space};
use vd_doc_rules::selection::{position_at, selection_rects, selection_text};
use vd_engine_base::image::{JpegScale, MAX_IMAGE_PIXELS, PictureCache, Scope, decode_image};
use vd_engine_base::js;
use vd_engine_base::scene::RenderError;
use vd_engine_pdf::display::{ImageSource, PageDisplay, PdfImage};
use vd_engine_pdf::geometry::IDENTITY;
use vd_engine_pdf::raster::{RasterOptions, draw_display, shrink_image};

use crate::budget::Budget;
use crate::live::node_box_in;
use crate::lower::{lower_artboard, new_env};
use crate::model::{VArtboard, VDocument};
use crate::open::VectorDeps;
use crate::paths::{high, union_box};
use crate::text::text_runs_of;

/// Artboards kept lowered.
const PAGE_CACHE: usize = 8;

/// A lowered artboard: its display list, the bytes of its images and its text runs.
struct Lowered {
    index: u32,
    display: PageDisplay,
    blobs: Vec<Arc<[u8]>>,
    runs: Vec<TextRun>,
}

/// What grows as artboards are drawn.
#[derive(Default)]
struct Cache {
    /// Least recently used first.
    pages: Vec<Arc<Lowered>>,
    notes: IndexSet<String>,
}

struct Handle {
    doc: VDocument,
    info: DocumentInfo,
    boards: Vec<VArtboard>,
    truncated: bool,
    max_bitmap_side: u32,
    view: PdfView,
    deps: VectorDeps,
    cache: RefCell<Cache>,
    /// Cache keys of the document's pictures and their reductions.
    scope: RefCell<Scope>,
}

/// The warning code a note is reported under.
fn warning_code(note: &str) -> WarningCode {
    // Each kind of note has one code
    match () {
        () if note.starts_with("image-") => WarningCode::ImageSkipped,
        () if note.starts_with("effect:") => WarningCode::EffectNotDrawn,
        () if note == "ops-capped" => WarningCode::ObjectNotDrawn,
        () => WarningCode::FeatureNotSupported,
    }
}

/// The artboards to show: the document's own, else one around the content, else a letter page.
fn boards_of(doc: &VDocument) -> Vec<VArtboard> {
    // The document's own come first
    if !doc.artboards.is_empty() {
        return doc.artboards.clone();
    }
    // Only geometry counts, and only a box with an area
    let found = doc.layers.iter().fold(None, |acc, n| union_box(acc, node_box_in(n, &IDENTITY)));
    let usable = found.filter(|&[x0, y0, x1, y1]| x1 > x0 && y1 > y0);
    let [x0, y0, x1, y1] = usable.unwrap_or([0.0, 0.0, 612.0, 792.0]);
    vec![VArtboard { name: "Artboard 1".to_owned(), x0, y0, x1, y1, color: None }]
}

/// Creates the handle.
pub(crate) fn create_vector_handle(doc: VDocument, limits: &OpenLimits, deps: VectorDeps) -> Box<dyn VectorHandle> {
    // At least one artboard is shown, however low the page limit
    let mut boards = boards_of(&doc);
    let truncated = boards.len() > limits.max_pages as usize;
    if truncated {
        boards.truncate((limits.max_pages as usize).max(1));
    }
    // A blank title is no title
    let title = Some(crate::js_trim(&doc.title).to_owned()).filter(|t| !t.is_empty());
    let info = DocumentInfo {
        kind: DocumentKind::Vector,
        source_format: "vectorcraft".into(),
        encrypted: false,
        title,
        author: None,
    };
    // The reader's notes are the first warnings
    let cache = RefCell::new(Cache { pages: Vec::new(), notes: doc.notes.clone() });
    let view = PdfView { paper: PaperTheme::Light };
    let max_bitmap_side = limits.max_bitmap_side;
    let scope = RefCell::default();
    Box::new(Handle { doc, info, boards, truncated, max_bitmap_side, view, deps, cache, scope })
}

fn locked(pictures: &Mutex<PictureCache>) -> MutexGuard<'_, PictureCache> {
    pictures.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The images of one artboard as the rasteriser asks for them.
struct PageImages<'a> {
    handle: &'a Handle,
    page: &'a Lowered,
}

impl PageImages<'_> {
    /// The kept picture under `tag`, or the one `make` gives now.
    fn keep(&self, id: usize, tag: &str, make: impl FnOnce() -> Option<PdfImage>) -> Option<PdfImage> {
        // Keyed by the image's own bytes, within this document's scope
        let owner = self.page.blobs.get(id)?;
        let mut scope = self.handle.scope.borrow_mut();
        let bitmap = locked(&self.handle.deps.pictures).keep(owner, tag, Some(&mut scope), || {
            make().map(|i| Bitmap { width: i.width, height: i.height, rgba: i.rgba })
        })?;
        Some(PdfImage { width: bitmap.width, height: bitmap.height, stencil: false, rgba: bitmap.rgba })
    }
}

impl ImageSource for PageImages<'_> {
    fn load(&self, id: usize, _scale: JpegScale) -> Option<PdfImage> {
        // Decoded once for the whole document, at full size
        let data = self.page.blobs.get(id)?;
        self.keep(id, "vector-image", || {
            let b = decode_image(data, MAX_IMAGE_PIXELS, JpegScale::Full)?;
            Some(PdfImage { width: b.width, height: b.height, stencil: false, rgba: b.rgba })
        })
    }

    fn shrunk(&self, id: usize, img: &PdfImage, factor: u32) -> PdfImage {
        let tag = format!("shrink:{factor}:{}x{}", img.width, img.height);
        let kept = self.keep(id, &tag, || Some(shrink_image(img, factor)));
        kept.unwrap_or_else(|| shrink_image(img, factor))
    }
}

impl Handle {
    /// The artboard record; an index from outside is checked here.
    fn board(&self, index: u32) -> Result<&VArtboard, EngineError> {
        let board = usize::try_from(index).ok().and_then(|i| self.boards.get(i));
        board.ok_or_else(|| EngineError::Validation { field: "page".into() })
    }

    /// Draws an artboard into a display list; damaged content shows a blank one.
    fn lower(
        &self,
        index: u32,
        notes: &mut IndexSet<String>,
        cancel: Option<&CancelToken>,
    ) -> Result<Lowered, EngineError> {
        // The display list first, then the runs
        let board = self.board(index)?;
        // Notes are kept apart until the artboard is done: a cancelled walk must not leave one behind
        let mut found = IndexSet::new();
        let mut env = new_env(&self.doc, board, &self.deps.fonts, &mut found, cancel);
        let drawn = lower_artboard(&mut env, board).and_then(|display| {
            // Laying the text out again for the runs is not charged against the drawing
            env.budget = Budget { cancel: cancel.cloned(), ..Budget::default() };
            Ok((display, text_runs_of(&mut env, board)?))
        });
        let blobs = std::mem::take(&mut env.blobs);
        // A cancelled walk stops short and must not be kept
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(EngineError::Cancelled);
        }
        notes.append(&mut found);
        let (display, runs) = match drawn {
            Ok(done) => done,
            Err(EngineError::Cancelled) => return Err(EngineError::Cancelled),
            // Damaged content must not take the viewer down
            Err(_) => {
                notes.insert("ops-capped".to_owned());
                let (width, height) = (board.x1 - board.x0, board.y1 - board.y0);
                (PageDisplay { width, height, ops: Vec::new() }, Vec::new())
            }
        };
        Ok(Lowered { index, display, blobs, runs })
    }

    /// The lowered artboard, kept for next time.
    fn lowered(&self, index: u32, cancel: Option<&CancelToken>) -> Result<Arc<Lowered>, EngineError> {
        let mut cache = self.cache.borrow_mut();
        // A kept artboard moves to the newest place
        if let Some(at) = cache.pages.iter().position(|p| p.index == index) {
            let page = cache.pages.remove(at);
            cache.pages.push(page.clone());
            return Ok(page);
        }
        let page = Arc::new(self.lower(index, &mut cache.notes, cancel)?);
        cache.pages.push(page.clone());
        // The oldest makes room
        if cache.pages.len() > PAGE_CACHE {
            cache.pages.remove(0);
        }
        Ok(page)
    }

    fn raster(
        &self,
        index: u32,
        scale: f64,
        area: Option<RectPt>,
        cancel: &CancelToken,
    ) -> Result<Bitmap, EngineError> {
        // A request already given up draws nothing
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        // A bitmap above the limit (or not a finite size) is refused before anything is made
        let (w, h) = match area {
            Some(a) => (a.w, a.h),
            None => {
                let b = self.board(index)?;
                (b.x1 - b.x0, b.y1 - b.y0)
            }
        };
        let side = high(w, h) * scale;
        if !(scale > 0.0 && side.is_finite() && side <= f64::from(self.max_bitmap_side)) {
            return Err(EngineError::Limit {
                limit: "maxBitmapSide".into(),
                value: Some(js::round(side) as u64),
                max: Some(u64::from(self.max_bitmap_side)),
            });
        }
        let page = self.lowered(index, Some(cancel))?;
        // The paper theme is applied by the rasteriser
        let options = RasterOptions { scale, area, paper: self.view.paper, cancel: Some(cancel) };
        draw_display(&page.display, &options, &PageImages { handle: self, page: &page }).map_err(|e| match e {
            RenderError::Cancelled => EngineError::Cancelled,
            RenderError::TooLarge => EngineError::OutOfMemory,
        })
    }

    /// The runs of an artboard; none for an index past the end.
    fn runs(&self, index: u32) -> Vec<TextRun> {
        self.lowered(index, None).map_or_else(|_| Vec::new(), |p| p.runs.clone())
    }

    /// A position past the last artboard is the start of the one after it, so a walk over artboards stays bounded.
    fn clamped(&self, p: Pos) -> Pos {
        let count = self.page_count();
        if p.page < count { p } else { Pos { page: count, run: 0, offset: 0 } }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // The decoded pictures of this document go back to the shared budget at once
        locked(&self.deps.pictures).forget(self.scope.get_mut());
    }
}

impl HandleBase for Handle {
    fn kind(&self) -> DocumentKind {
        DocumentKind::Vector
    }

    fn info(&self) -> &DocumentInfo {
        &self.info
    }

    fn warnings(&self) -> Vec<Warning> {
        // The count is how many distinct features were approximated or left out
        let mut counts: Vec<Warning> = Vec::new();
        for note in &self.cache.borrow().notes {
            let code = warning_code(note);
            // Codes keep the order they were first met in
            match counts.iter_mut().find(|w| w.code == code) {
                Some(w) => w.count = w.count.saturating_add(1),
                None => counts.push(Warning { code, count: 1 }),
            }
        }
        if self.truncated {
            counts.push(Warning { code: WarningCode::PagesTruncated, count: 1 });
        }
        counts
    }

    fn missing_fonts(&self) -> Vec<String> {
        Vec::new()
    }
}

/// The hits of one artboard's runs, up to `max` in all.
fn page_hits(
    index: u32,
    runs: &[TextRun],
    (query, options, max): (&str, &FindOptions, usize),
    cancel: &CancelToken,
    hits: &mut Vec<FindHit>,
) -> Result<(), EngineError> {
    // The matched length is that of the query with its white space collapsed
    let words: Vec<&str> = query.split(is_js_space).filter(|w| !w.is_empty()).collect();
    let length = js::utf16_len(&words.join(" "));
    for run in runs {
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        // Units once for the run: a long line can hold as many hits as characters
        let units: Vec<u16> = run.text.encode_utf16().collect();
        for at in find_in_text(&run.text, query, options) {
            if hits.len() >= max {
                return Ok(());
            }
            // From the edge of the first matched unit to the edge after the last
            let end = at.saturating_add(length).min(units.len());
            let x0 = run.edges_pt.get(at).copied().unwrap_or(run.rect.x);
            let x1 = run.edges_pt.get(end).copied().unwrap_or(run.rect.x + run.rect.w);
            // The line's full height
            let rect = RectPt { x: x0, y: run.rect.y, w: x1 - x0, h: run.rect.h };
            let text = String::from_utf16_lossy(units.get(at.min(end)..end).unwrap_or_default());
            hits.push(FindHit::Paged { index, rect, text });
        }
    }
    Ok(())
}

impl PagedHandle for Handle {
    fn page_count(&self) -> u32 {
        u32::try_from(self.boards.len()).unwrap_or(u32::MAX)
    }

    fn page_size(&self, index: u32) -> Result<SizePt, EngineError> {
        let b = self.board(index)?;
        Ok(SizePt { w: b.x1 - b.x0, h: b.y1 - b.y0 })
    }

    fn render(&self, request: &PageRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.raster(request.page, request.scale, None, cancel)
    }

    fn render_area(&self, request: &AreaRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.raster(request.page, request.scale, Some(request.area), cancel)
    }

    fn hit_test(&self, page: u32, point: PointPt) -> Option<Hit> {
        let pos = position_at(page, &self.runs(page), point)?;
        Some(Hit { pos: Some(pos), ..Hit::default() })
    }

    fn selection_rects(&self, from: Pos, to: Pos) -> Vec<PageRect> {
        selection_rects(self.clamped(from), self.clamped(to), &|i| self.runs(i))
    }

    fn text_runs(&self, page: u32) -> Vec<TextRun> {
        self.runs(page)
    }

    fn text(&self, range: Option<(Pos, Pos)>) -> String {
        // A range is the shared selection rule's job
        if let Some((from, to)) = range {
            return selection_text(self.clamped(from), self.clamped(to), &|i| self.runs(i));
        }
        // Every artboard's text in order, a blank line between artboards
        let pages = (0..self.page_count()).map(|i| {
            let lines: Vec<String> = self.runs(i).into_iter().map(|r| r.text).collect();
            lines.join("\n")
        });
        pages.filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        let mut hits = Vec::new();
        let max = options.max_results.map_or(usize::MAX, |m| m as usize);
        // Artboard by artboard until enough is found
        for index in 0..self.page_count() {
            if hits.len() >= max {
                break;
            }
            // Checked between artboards, as lowering one can be slow
            if cancel.is_cancelled() {
                return Err(EngineError::Cancelled);
            }
            let page = self.lowered(index, Some(cancel))?;
            page_hits(index, &page.runs, (query, options, max), cancel, &mut hits)?;
        }
        Ok(hits)
    }

    fn outline(&self) -> Vec<OutlineItem> {
        // One entry per artboard
        // Titled with the artboard's name
        let item = |(i, b): (usize, &VArtboard)| OutlineItem {
            title: b.name.clone(),
            level: 1,
            target: OutlineTarget { kind: OutlineKind::Page, index: u32::try_from(i).unwrap_or(u32::MAX) },
            children: Vec::new(),
        };
        self.boards.iter().enumerate().map(item).collect()
    }

    fn links(&self, _page: u32) -> Vec<LinkRegion> {
        Vec::new()
    }
}

impl VectorHandle for Handle {
    fn set_view(&mut self, view: PdfView) {
        self.view = view;
    }
}
