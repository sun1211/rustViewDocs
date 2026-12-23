//! The `DesignHandle`: screen sizes, bitmaps (whole screen and tiles), text runs, hit testing, selection, find and the
//! outline of document pages with their screens. A screen is lowered on first use (a few are kept) and rasterised per
//! call by the PDF engine's display-list rasteriser. One that fails to lower is shown blank with a warning.
// Ported: $SRC packages/engine-ts/src/design/handle.ts
// Engine: $FIGCRAFT render (export of a frame), doc::Document::pages

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use indexmap::IndexSet;
use vd_contracts::{
    AreaRenderRequest, Bitmap, CancelToken, DesignHandle, DocumentInfo, DocumentKind, EngineError, FindHit,
    FindOptions, HandleBase, Hit, LinkRegion, OpenLimits, OutlineItem, OutlineKind, OutlineTarget, PageRect,
    PageRenderRequest, PagedHandle, PaperTheme, PdfView, PointPt, Pos, RectPt, SizePt, TextRun, Warning, WarningCode,
};
use vd_doc_rules::find::{find_in_text, is_js_space};
use vd_doc_rules::selection::{position_at, selection_rects, selection_text};
use vd_engine_base::image::{JpegScale, MAX_IMAGE_PIXELS, PictureCache, Scope, decode_image};
use vd_engine_base::js;
use vd_engine_base::scene::RenderError;
use vd_engine_pdf::display::{ImageSource, PageDisplay, PdfImage};
use vd_engine_pdf::raster::{RasterOptions, draw_display, shrink_image};

use crate::context::Env;
use crate::lower::{lower_screen, screen_box};
use crate::model::{DDocument, DNode, id_key};
use crate::open::DesignDeps;
use crate::shapes::high;

/// Screens kept lowered.
const PAGE_CACHE: usize = 8;
/// Most entries of the pages' child lists looked at for screens.
// Why: a page may be listed thousands of times, each time with a long list
const MAX_SCAN: usize = 2_000_000;

/// A lowered screen: its display list, the bytes of its images and its text runs.
struct Lowered {
    index: u32,
    display: PageDisplay,
    blobs: Vec<Arc<[u8]>>,
    runs: Vec<TextRun>,
}

/// What grows as screens are drawn.
#[derive(Default)]
struct Cache {
    /// Least recently used first.
    pages: Vec<Arc<Lowered>>,
    notes: IndexSet<String>,
}

/// A screen: a top-level node and the page that holds it.
#[derive(Clone, Copy)]
struct Screen {
    page: f64,
    node: f64,
}

struct Handle {
    doc: DDocument,
    info: DocumentInfo,
    screens: Vec<Screen>,
    truncated: bool,
    max_bitmap_side: u32,
    view: PdfView,
    deps: DesignDeps,
    cache: RefCell<Cache>,
    /// Cache keys of the document's pictures and their reductions.
    scope: RefCell<Scope>,
}

/// The warning code a note is reported under.
fn warning_code(note: &str) -> WarningCode {
    // Images, effects and budget overruns have codes of their own
    match () {
        () if note.starts_with("image-") => WarningCode::ImageSkipped,
        () if note.starts_with("effect:") => WarningCode::EffectNotDrawn,
        () if note == "ops-capped" => WarningCode::ObjectNotDrawn,
        () => WarningCode::FeatureNotSupported,
    }
}

/// Whether a top-level node is drawn as a screen.
fn is_screen(n: &DNode) -> bool {
    let shown = n.visible && n.node_type != "slice" && n.node_type != "page";
    shown && n.width > 0.0 && n.height > 0.0 && n.width <= 200_000.0 && n.height <= 200_000.0
}

/// The screens of a document: the top-level nodes of every page that draw something; at most `max` of them, with
/// whether some were left out.
fn screens_of(doc: &DDocument, max: usize) -> (Vec<Screen>, bool) {
    // Pages in order, their children in order
    let mut out = Vec::new();
    let mut scanned = 0usize;
    let mut cut = false;
    for &id in &doc.pages {
        let Some(page) = doc.nodes.get(id) else { continue };
        for &child in &page.children {
            scanned = scanned.saturating_add(1);
            // Stops after a fixed number of entries, whatever they are
            if scanned > MAX_SCAN {
                return (out, true);
            }
            if doc.nodes.get(child).is_some_and(is_screen) {
                // One screen more than allowed is enough to know that some are left out
                // The rest is still asked for: a Figma file notes what it cannot draw as each screen is made
                if out.len() >= max {
                    cut = true;
                    continue;
                }
                out.push(Screen { page: id, node: child });
            }
        }
    }
    (out, cut)
}

/// Creates the handle over a document model. A document without screens has no page.
#[must_use]
pub fn create_design_handle(doc: DDocument, limits: &OpenLimits, deps: DesignDeps) -> Box<dyn DesignHandle> {
    // At least one screen is shown, however low the page limit
    let max = limits.max_pages as usize;
    let (screens, cut) = screens_of(&doc, max.max(1));
    let truncated = cut || screens.len() > max;
    // A blank title is no title
    let title = Some(doc.name.trim_matches(is_js_space).to_owned()).filter(|t| !t.is_empty());
    let info = DocumentInfo {
        kind: DocumentKind::Design,
        source_format: doc.source.into(),
        encrypted: false,
        title,
        author: None,
    };
    // The reader's notes are the first warnings, and those met while the screens were made
    let mut notes = doc.notes.clone();
    doc.nodes.late_notes(&mut notes);
    let cache = RefCell::new(Cache { pages: Vec::new(), notes });
    let view = PdfView { paper: PaperTheme::Light };
    let max_bitmap_side = limits.max_bitmap_side;
    let scope = RefCell::default();
    Box::new(Handle { doc, info, screens, truncated, max_bitmap_side, view, deps, cache, scope })
}

fn locked(pictures: &Mutex<PictureCache>) -> MutexGuard<'_, PictureCache> {
    pictures.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The images of one screen as the rasteriser asks for them.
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
        // Decoded once for the whole document, at full size, within the pixel budget
        let data = self.page.blobs.get(id)?;
        self.keep(id, "design-image", || {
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
    /// The screen record; an index from outside is checked here.
    fn screen(&self, index: u32) -> Result<(&DNode, &DNode), EngineError> {
        let found = usize::try_from(index).ok().and_then(|i| self.screens.get(i));
        let nodes = found.and_then(|s| self.doc.nodes.get(s.page).zip(self.doc.nodes.get(s.node)));
        nodes.ok_or_else(|| EngineError::Validation { field: "page".into() })
    }

    /// Draws a screen into a display list; damaged content shows a blank one.
    fn lower(
        &self,
        index: u32,
        notes: &mut IndexSet<String>,
        cancel: Option<&CancelToken>,
    ) -> Result<Lowered, EngineError> {
        let (page, node) = self.screen(index)?;
        // Notes are kept apart until the screen is done: a cancelled walk must not leave one behind
        let mut found = IndexSet::new();
        let mut env = Env::new(&self.doc, &self.deps.fonts, &mut found, cancel);
        let mut display = lower_screen(&mut env, page, node);
        let (blobs, mut runs, failed) = (std::mem::take(&mut env.blobs), std::mem::take(&mut env.runs), env.failed);
        // A cancelled walk stops short and must not be kept
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(EngineError::Cancelled);
        }
        notes.append(&mut found);
        if failed {
            notes.insert("ops-capped".to_owned());
            display.ops.clear();
            runs.clear();
        }
        Ok(Lowered { index, display, blobs, runs })
    }

    /// The lowered screen, kept for next time.
    fn lowered(&self, index: u32, cancel: Option<&CancelToken>) -> Result<Arc<Lowered>, EngineError> {
        let mut cache = self.cache.borrow_mut();
        // A kept screen moves to the newest place
        if let Some(at) = cache.pages.iter().position(|p| p.index == index) {
            let page = cache.pages.remove(at);
            cache.pages.push(page.clone());
            return Ok(page);
        }
        let page = Arc::new(self.lower(index, &mut cache.notes, cancel)?);
        // Notes met while this screen's nodes were made
        self.doc.nodes.late_notes(&mut cache.notes);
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
        let b = screen_box(self.screen(index)?.1);
        // A bitmap above the limit (or not a finite size) is refused before anything is made
        let (w, h) = area.map_or((b[2] - b[0], b[3] - b[1]), |a| (a.w, a.h));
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

    /// The runs of a screen; none for an index past the end.
    fn runs(&self, index: u32) -> Vec<TextRun> {
        self.lowered(index, None).map_or_else(|_| Vec::new(), |p| p.runs.clone())
    }

    /// A position past the last screen is the start of the one after it, so a walk over screens stays bounded.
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
        DocumentKind::Design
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

/// The hits of one screen's runs, up to `max` in all.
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
            let rect = RectPt { x: x0, y: run.rect.y, w: x1 - x0, h: run.rect.h };
            let text = String::from_utf16_lossy(units.get(at.min(end)..end).unwrap_or_default());
            hits.push(FindHit::Paged { index, rect, text });
        }
    }
    Ok(())
}

/// The outline: document pages (screens of one page are neighbours) with their screens as children.
fn outline_of(doc: &DDocument, screens: &[Screen]) -> Vec<OutlineItem> {
    let mut items: Vec<OutlineItem> = Vec::new();
    let mut groups: HashMap<u64, usize> = HashMap::new();
    // Every entry jumps to a page of the viewer
    let entry = |title: String, level, index, children| OutlineItem {
        title,
        level,
        target: OutlineTarget { kind: OutlineKind::Page, index },
        children,
    };
    // A document page jumps to its first screen
    for (i, s) in screens.iter().enumerate() {
        let Some((page, node)) = doc.nodes.get(s.page).zip(doc.nodes.get(s.node)) else { continue };
        let index = u32::try_from(i).unwrap_or(u32::MAX);
        let key = id_key(s.page);
        // A page without a name is never found again, so each of its screens gets an entry of its own
        let known = groups.get(&key).copied().filter(|_| !page.name.is_empty());
        let at = known.unwrap_or_else(|| {
            let title = if page.name.is_empty() { "Page".to_owned() } else { page.name.clone() };
            items.push(entry(title, 1, index, Vec::new()));
            groups.insert(key, items.len().saturating_sub(1));
            items.len().saturating_sub(1)
        });
        let title = if node.name.is_empty() { format!("Screen {}", i.saturating_add(1)) } else { node.name.clone() };
        // The screen under its page
        if let Some(group) = items.get_mut(at) {
            group.children.push(entry(title, 2, index, Vec::new()));
        }
    }
    items
}

impl PagedHandle for Handle {
    fn page_count(&self) -> u32 {
        u32::try_from(self.screens.len()).unwrap_or(u32::MAX)
    }

    fn page_size(&self, index: u32) -> Result<SizePt, EngineError> {
        let b = screen_box(self.screen(index)?.1);
        Ok(SizePt { w: b[2] - b[0], h: b[3] - b[1] })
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
        // A range uses the runs of its pages
        if let Some((from, to)) = range {
            return selection_text(self.clamped(from), self.clamped(to), &|i| self.runs(i));
        }
        // Every screen's text in order, a blank line between screens
        let pages = (0..self.page_count()).map(|i| {
            let lines: Vec<String> = self.runs(i).into_iter().map(|r| r.text).collect();
            lines.join("\n")
        });
        pages.filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        let mut hits = Vec::new();
        let max = options.max_results.map_or(usize::MAX, |m| m as usize);
        // Screen by screen until enough is found
        for index in 0..self.page_count() {
            if hits.len() >= max {
                break;
            }
            // Checked between screens, as lowering one can be slow
            if cancel.is_cancelled() {
                return Err(EngineError::Cancelled);
            }
            let page = self.lowered(index, Some(cancel))?;
            page_hits(index, &page.runs, (query, options, max), cancel, &mut hits)?;
        }
        Ok(hits)
    }

    fn outline(&self) -> Vec<OutlineItem> {
        outline_of(&self.doc, &self.screens)
    }

    fn links(&self, _page: u32) -> Vec<LinkRegion> {
        Vec::new()
    }
}

impl DesignHandle for Handle {
    fn set_view(&mut self, view: PdfView) {
        self.view = view;
    }
}
