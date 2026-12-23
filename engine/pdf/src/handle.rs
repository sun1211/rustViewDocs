//! The `PdfHandle` over an open document: info, warnings, page sizes, rendering, text, find, bookmarks and links.
//! Interpreted pages are kept (a few, least recently used first out) so zooming re-rasterises without re-interpreting.
// Ported: $SRC packages/engine-ts/src/pdf/handle.ts

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use vd_doc_rules::find::{find_in_text, is_js_space as is_query_space};
use vd_doc_rules::selection::{position_at, selection_rects, selection_text};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::{JpegScale, PictureCache, Scope};
use vd_engine_base::scene::{DEFAULT_PICTURE_BYTES, RenderError};

use vd_contracts::{
    AreaRenderRequest, Bitmap, CancelToken, DocumentInfo, DocumentKind, EngineError, FindHit, FindOptions, HandleBase,
    Hit, LinkRegion, OutlineItem, PageRect, PageRenderRequest, PagedHandle, PaperTheme, PdfHandle, PdfView, PointPt,
    Pos, RectPt, SizePt, TextRun, Warning, WarningCode,
};

use crate::display::{ImageSource, PageDisplay, PdfImage};
use crate::document::PdfDocument;
use crate::image::decode_pdf_image;
use crate::interp::{FontStore, ImageEntry, ImageOwners, InterpContext};
use crate::objects::{PdfDict, PdfObj, entry, text_of};
use crate::outline::read_outline;
use crate::page::{Destinations, PdfPageInfo, collect_pages, hidden_groups, interpret_page, page_links};
use crate::raster::{RasterOptions, draw_display, shrink_image};
use crate::text::{build_runs, page_text};

/// Interpreted pages kept (the ones being viewed), pages whose text alone is kept (find, indexing), pages whose
/// links are kept, and what the scan for missing fonts looks at.
const PAGE_CACHE: usize = 10;
const RUNS_CACHE: usize = 64;
const LINKS_CACHE: usize = 64;
const MISSING_SCAN_PAGES: usize = 200;
const MISSING_SCAN_FONTS: usize = 2000;

/// What a document shares with its engine.
#[derive(Clone)]
pub struct PdfDeps {
    pub fonts: Arc<FontDb>,
    /// The budget for decoded pictures and their reductions.
    pub pictures: Arc<Mutex<PictureCache>>,
    /// Whether JPEGs drawn small may be decoded at reduced size.
    pub reduced_jpeg: bool,
}

impl Default for PdfDeps {
    /// No fonts and a picture budget of its own.
    fn default() -> Self {
        let pictures = Arc::new(Mutex::new(PictureCache::new(DEFAULT_PICTURE_BYTES)));
        Self { fonts: Arc::default(), pictures, reduced_jpeg: true }
    }
}

/// One interpreted page and the images it draws.
struct Page {
    index: u32,
    display: PageDisplay,
    images: Vec<ImageEntry>,
    runs: Arc<Vec<TextRun>>,
    /// Cache keys of the page's inline images, which go when the page does.
    inline: RefCell<Scope>,
}

/// What rendering keeps between calls.
#[derive(Default)]
struct Cache {
    fonts: FontStore,
    owners: ImageOwners,
    /// Least recently used first.
    pages: Vec<Page>,
    /// Text of pages read without being viewed, least recently used first.
    runs: Vec<(u32, Arc<Vec<TextRun>>)>,
    /// The page whose text was read last, in case it is shown next.
    stash: Option<Page>,
    links: Vec<(u32, Vec<LinkRegion>)>,
}

struct Handle {
    doc: PdfDocument,
    info: DocumentInfo,
    pages: Vec<PdfPageInfo>,
    /// The page walk stopped at the cap.
    truncated: bool,
    view: PdfView,
    deps: PdfDeps,
    hidden_ocgs: HashSet<i64>,
    /// Page object numbers → indexes, for destinations and bookmarks.
    page_index: HashMap<i64, u32>,
    outline: OnceCell<Vec<OutlineItem>>,
    missing: Vec<String>,
    cache: RefCell<Cache>,
    /// Cache keys of the document's image objects and their reductions.
    pictures: RefCell<Scope>,
}

/// White space as JavaScript's `trim` sees it.
fn is_js_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

/// A text entry of /Info, trimmed; `None` when missing or blank.
fn info_text(doc: &PdfDocument, key: &str) -> Result<Option<String>, EngineError> {
    let Some(info) = doc.dict(entry(&doc.trailer(), "Info"))? else { return Ok(None) };
    // The entry may be a reference
    let value = doc.resolve(entry(&info, key))?;
    let text = value.as_string().map(|s| text_of(s).trim_matches(is_js_space).to_owned());
    Ok(text.filter(|s| !s.is_empty()))
}

/// Creates the handle; a document with no pages is damaged.
///
/// # Errors
/// A damaged document, or a typed error from loading its pages.
pub fn create_pdf_handle(doc: PdfDocument, deps: PdfDeps) -> Result<Box<dyn PdfHandle>, EngineError> {
    // The page tree is walked once, up to the page cap
    let (pages, truncated) = collect_pages(&doc, doc.limits().max_pages)?;
    if pages.is_empty() {
        return Err(EngineError::CorruptDocument { reason: "no pages".into() });
    }
    // Title and author come from the trailer's /Info dictionary as PDF text strings
    let info = DocumentInfo {
        kind: DocumentKind::Pdf,
        source_format: "pdf".into(),
        encrypted: doc.encrypted(),
        title: info_text(&doc, "Title")?,
        author: info_text(&doc, "Author")?,
    };
    let view = PdfView { paper: PaperTheme::Light };
    let hidden_ocgs = hidden_groups(&doc)?;
    // Both are fixed for the life of the document
    let missing = scan_missing_fonts(&doc, &pages)?;
    let (cache, pictures) = (RefCell::default(), RefCell::default());
    // A page object listed twice keeps its first index
    // Direct page objects have no number and cannot be named
    let mut page_index = HashMap::new();
    for (index, page) in (0u32..).zip(&pages) {
        if page.num >= 0 {
            page_index.entry(page.num).or_insert(index);
        }
    }
    let outline = OnceCell::new();
    Ok(Box::new(Handle {
        doc,
        info,
        pages,
        truncated,
        view,
        deps,
        hidden_ocgs,
        page_index,
        outline,
        missing,
        cache,
        pictures,
    }))
}

/// Whether a base font name is one of the standard 14 (or their common other names).
fn is_standard_font(name: &str) -> bool {
    // Spaces, commas, dashes and underscores do not tell names apart
    let plain: String = name.chars().filter(|&c| !(is_js_space(c) || ",_-".contains(c))).collect();
    let plain = plain.to_ascii_lowercase();
    ["helvetica", "arial", "times", "timesnewroman", "courier", "couriernew", "symbol", "zapfdingbats"]
        .iter()
        .any(|family| plain.starts_with(family))
}

/// The base font name when the font is neither embedded nor standard.
fn missing_name(doc: &PdfDocument, font: &Arc<PdfDict>) -> Result<Option<String>, EngineError> {
    let subtype = doc.name(font, "Subtype")?;
    if subtype.as_deref() == Some("Type3") {
        return Ok(None);
    }
    // Composite fonts keep their descriptor in the descendant font
    let holder = if subtype.as_deref() == Some("Type0") {
        let first = doc.array(font, "DescendantFonts")?.and_then(|a| a.first().cloned());
        first.map(|d| doc.dict(&d)).transpose()?.flatten()
    } else {
        Some(font.clone())
    };
    let descriptor = holder.map(|h| doc.dict(entry(&h, "FontDescriptor"))).transpose()?.flatten();
    // A program stream under any FontFile key means the font is embedded
    if let Some(descriptor) = descriptor {
        for key in ["FontFile", "FontFile2", "FontFile3"] {
            if matches!(doc.resolve(entry(&descriptor, key))?, PdfObj::Stream(_)) {
                return Ok(None);
            }
        }
    }
    let name = doc.name(font, "BaseFont")?.unwrap_or_default();
    // A subset prefix is six capitals and a plus
    let subset =
        name.as_bytes().get(..7).is_some_and(|p| p.ends_with(b"+") && p.iter().take(6).all(u8::is_ascii_uppercase));
    let base = if subset { name.get(7..).unwrap_or_default() } else { &name };
    Ok(Some(base.to_owned()).filter(|b| !b.is_empty() && !is_standard_font(b)))
}

/// Names of fonts the first pages use that will be substituted, sorted.
fn scan_missing_fonts(doc: &PdfDocument, pages: &[PdfPageInfo]) -> Result<Vec<String>, EngineError> {
    let mut missing = BTreeSet::new();
    // Each font dictionary is looked at once however many pages share it; the list keeps them alive
    let mut seen: Vec<Arc<PdfDict>> = Vec::new();
    let mut addresses = HashSet::new();
    for page in pages.iter().take(MISSING_SCAN_PAGES) {
        // Pages without font resources add nothing
        let Some(resources) = &page.resources else { continue };
        let Some(fonts) = doc.dict(entry(resources, "Font"))? else { continue };
        // Past the cap no more fonts are looked at
        for value in fonts.values() {
            let Some(font) = doc.dict(value)? else { continue };
            if seen.len() >= MISSING_SCAN_FONTS || !addresses.insert(Arc::as_ptr(&font) as usize) {
                continue;
            }
            missing.extend(missing_name(doc, &font)?);
            seen.push(font);
        }
    }
    Ok(missing.into_iter().collect())
}

/// A poisoned cache is still a cache.
fn locked(pictures: &Mutex<PictureCache>) -> MutexGuard<'_, PictureCache> {
    pictures.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The images of one page as the rasteriser asks for them.
struct PageImages<'a> {
    handle: &'a Handle,
    page: &'a Page,
}

impl PageImages<'_> {
    /// The kept picture under `tag`, or the one `make` gives now.
    fn keep(&self, entry: &ImageEntry, tag: &str, make: impl FnOnce() -> Option<PdfImage>) -> Option<PdfImage> {
        // Inline pictures are noted with their page, objects with the document
        let scope = if entry.inline { &self.page.inline } else { &self.handle.pictures };
        let stencil = entry.stencil;
        // A decode that fails is remembered by the cache and not tried again
        let bitmap =
            locked(&self.handle.deps.pictures).keep(&entry.owner, tag, Some(&mut scope.borrow_mut()), || {
                make().map(|i| Bitmap { width: i.width, height: i.height, rgba: i.rgba })
            })?;
        Some(PdfImage { width: bitmap.width, height: bitmap.height, stencil, rgba: bitmap.rgba })
    }
}

impl ImageSource for PageImages<'_> {
    fn load(&self, id: usize, scale: JpegScale) -> Option<PdfImage> {
        let image = self.page.images.get(id)?;
        let doc = &self.handle.doc;
        // A full-size decode that is already kept serves every draw
        let full = locked(&self.handle.deps.pictures).peek(&image.owner, "pdf-image").is_some();
        let scale = if full { JpegScale::Full } else { scale };
        // Each size is kept under its own tag
        let tag = match scale.denominator() {
            1 => "pdf-image".to_owned(),
            d => format!("pdf-image/{d}"),
        };
        self.keep(image, &tag, || {
            decode_pdf_image(doc, &image.stream, image.resources.as_deref(), scale).unwrap_or_else(|_| {
                doc.warn(WarningCode::ImageSkipped);
                None
            })
        })
    }

    fn shrunk(&self, id: usize, img: &PdfImage, factor: u32) -> PdfImage {
        let tag = format!("shrink:{factor}:{}x{}", img.width, img.height);
        let kept = self.page.images.get(id).and_then(|e| self.keep(e, &tag, || Some(shrink_image(img, factor))));
        kept.unwrap_or_else(|| shrink_image(img, factor))
    }
}

impl Handle {
    /// The page record; an index from outside is checked here.
    fn page(&self, index: u32) -> Result<&PdfPageInfo, EngineError> {
        let page = usize::try_from(index).ok().and_then(|i| self.pages.get(i));
        page.ok_or_else(|| EngineError::Validation { field: "page".into() })
    }

    /// Interprets a page without keeping it; a failure gives a blank page and a warning.
    fn interpret(&self, cache: &mut Cache, index: u32, cancel: &CancelToken) -> Result<Page, EngineError> {
        // The index is checked before anything is made
        let info = self.page(index)?;
        let mut images = Vec::new();
        let Cache { fonts, owners, .. } = cache;
        // Fonts and cache keys are kept across pages; the image list is this page's
        let mut context = InterpContext {
            doc: &self.doc,
            fonts: &self.deps.fonts,
            font_store: fonts,
            hidden_ocgs: &self.hidden_ocgs,
            owners,
            images: &mut images,
            reduced_jpeg: self.deps.reduced_jpeg,
            cancel: Some(cancel),
        };
        // A page that cannot be read is shown blank, with a warning; a cancelled one is not kept
        let (display, runs) = match interpret_page(&mut context, info) {
            Ok(page) => (page.display, build_runs(&page.glyphs)),
            Err(EngineError::Cancelled) => return Err(EngineError::Cancelled),
            Err(_) => {
                self.doc.warn(WarningCode::ObjectNotDrawn);
                (PageDisplay { width: info.width, height: info.height, ops: Vec::new() }, Vec::new())
            }
        };
        Ok(Page { index, display, images, runs: Arc::new(runs), inline: RefCell::default() })
    }

    /// Makes the page the most recently used of the page cache, interpreting it when needed.
    fn view_page(&self, cache: &mut Cache, index: u32, cancel: &CancelToken) -> Result<(), EngineError> {
        if let Some(at) = cache.pages.iter().position(|p| p.index == index) {
            let page = cache.pages.remove(at);
            cache.pages.push(page);
            return Ok(());
        }
        // The page whose text was just read is the one about to be shown: it is reused
        let page = match cache.stash.take_if(|p| p.index == index) {
            Some(page) => page,
            None => self.interpret(cache, index, cancel)?,
        };
        // The least recently used page goes, its inline pictures with it
        cache.pages.push(page);
        if cache.pages.len() > PAGE_CACHE {
            let mut old = cache.pages.remove(0);
            locked(&self.deps.pictures).forget(old.inline.get_mut());
        }
        Ok(())
    }

    /// The text runs of a page; a page that is not being viewed is read without entering the page cache.
    fn runs_of(&self, index: u32, cancel: &CancelToken) -> Result<Arc<Vec<TextRun>>, EngineError> {
        // A page that does not exist has no text
        if self.page(index).is_err() {
            return Ok(Arc::default());
        }
        let mut cache = self.cache.borrow_mut();
        // A page being viewed answers from the page cache, without changing its place: reading is not viewing
        if let Some(page) = cache.pages.iter().find(|p| p.index == index) {
            return Ok(page.runs.clone());
        }
        // A page read for its text before moves to the end of the runs cache
        if let Some(at) = cache.runs.iter().position(|r| r.0 == index) {
            let kept = cache.runs.remove(at);
            let runs = kept.1.clone();
            cache.runs.push(kept);
            return Ok(runs);
        }
        // Only the runs are kept, and the page itself in the one-entry stash
        let page = self.interpret(&mut cache, index, cancel)?;
        let runs = page.runs.clone();
        cache.stash = Some(page);
        cache.runs.push((index, runs.clone()));
        if cache.runs.len() > RUNS_CACHE {
            cache.runs.remove(0);
        }
        Ok(runs)
    }

    /// The runs for the callers that cannot cancel; no runs for a page that does not exist.
    fn runs(&self, index: u32) -> Vec<TextRun> {
        self.runs_of(index, &CancelToken::default()).map(|r| r.to_vec()).unwrap_or_default()
    }

    /// A position past the last page is the start of the page after it, so a walk over pages stays bounded.
    fn clamped(&self, pos: Pos) -> Pos {
        let count = self.page_count();
        if pos.page < count { pos } else { Pos { page: count, run: 0, offset: 0 } }
    }

    /// Rasterises a page or a rectangle of it.
    fn raster(
        &self,
        index: u32,
        scale: f64,
        area: Option<RectPt>,
        cancel: &CancelToken,
    ) -> Result<Bitmap, EngineError> {
        // Cancellation and the page index are answered before anything else
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        self.page(index)?;
        let mut cache = self.cache.borrow_mut();
        // The page asked for is now the last of the cache
        self.view_page(&mut cache, index, cancel)?;
        let Some(page) = cache.pages.last() else { return Err(EngineError::Validation { field: "page".into() }) };
        let options = RasterOptions { scale, area, paper: self.view.paper, cancel: Some(cancel) };
        draw_display(&page.display, &options, &PageImages { handle: self, page }).map_err(|e| match e {
            RenderError::Cancelled => EngineError::Cancelled,
            RenderError::TooLarge => EngineError::OutOfMemory,
        })
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // The decoded pictures of this document go back to the shared budget at once
        let mut pictures = locked(&self.deps.pictures);
        pictures.forget(self.pictures.get_mut());
        for page in &mut self.cache.get_mut().pages {
            pictures.forget(page.inline.get_mut());
        }
    }
}

impl HandleBase for Handle {
    fn kind(&self) -> DocumentKind {
        DocumentKind::Pdf
    }

    fn info(&self) -> &DocumentInfo {
        &self.info
    }

    fn warnings(&self) -> Vec<Warning> {
        // What the reader met, plus the page cap
        let mut warnings = self.doc.warnings();
        if self.truncated {
            warnings.push(Warning { code: WarningCode::PagesTruncated, count: 1 });
        }
        // One count per substituted font name
        let substituted = u32::try_from(self.missing.len()).unwrap_or(u32::MAX);
        if substituted > 0 {
            warnings.push(Warning { code: WarningCode::FontsSubstituted, count: substituted });
        }
        warnings
    }

    fn missing_fonts(&self) -> Vec<String> {
        self.missing.clone()
    }
}

impl PagedHandle for Handle {
    fn page_count(&self) -> u32 {
        u32::try_from(self.pages.len()).unwrap_or(u32::MAX)
    }

    fn page_size(&self, index: u32) -> Result<SizePt, EngineError> {
        let page = self.page(index)?;
        Ok(SizePt { w: page.width, h: page.height })
    }

    fn render(&self, request: &PageRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.raster(request.page, request.scale, None, cancel)
    }

    fn render_area(&self, request: &AreaRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.raster(request.page, request.scale, Some(request.area), cancel)
    }

    fn hit_test(&self, page: u32, point: PointPt) -> Option<Hit> {
        // A page that does not exist has nothing under any point
        self.page(page).ok()?;
        // Links take priority over text positions
        let inside = |l: &LinkRegion| {
            let r = l.rect;
            point.x >= r.x && point.x <= r.x + r.w && point.y >= r.y && point.y <= r.y + r.h
        };
        let link = self.links(page).into_iter().find(inside);
        let pos = position_at(page, &self.runs(page), point);
        (link.is_some() || pos.is_some()).then_some(Hit { pos, link, shape_id: None })
    }

    fn selection_rects(&self, from: Pos, to: Pos) -> Vec<PageRect> {
        selection_rects(self.clamped(from), self.clamped(to), &|i| self.runs(i))
    }

    fn text_runs(&self, page: u32) -> Vec<TextRun> {
        self.runs(page)
    }

    fn text(&self, range: Option<(Pos, Pos)>) -> String {
        // A range uses the page runs
        if let Some((from, to)) = range {
            return selection_text(self.clamped(from), self.clamped(to), &|i| self.runs(i));
        }
        // No range gives every page's text in order, pages separated by a blank line
        let pages = (0..self.page_count()).map(|i| page_text(&self.runs(i)));
        pages.filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        let mut hits = Vec::new();
        // No limit given means every hit
        let max = options.max_results.map_or(usize::MAX, |m| usize::try_from(m).unwrap_or(usize::MAX));
        // v1.0 sizes a hit by the collapsed query, which is not cut at the query length cap
        let words: Vec<&str> = query.split(is_query_space).filter(|w| !w.is_empty()).collect();
        let length = words.join(" ").encode_utf16().count();
        // Pages are searched in order until enough is found
        for index in 0..self.page_count() {
            if hits.len() >= max {
                break;
            }
            if cancel.is_cancelled() {
                return Err(EngineError::Cancelled);
            }
            for run in self.runs_of(index, cancel)?.iter() {
                let found = find_in_text(&run.text, query, options);
                if found.is_empty() {
                    continue;
                }
                let units: Vec<u16> = run.text.encode_utf16().collect();
                // Each hit carries the exact edge-based rectangle of its characters
                for at in found {
                    if hits.len() >= max {
                        break;
                    }
                    let end = at.saturating_add(length);
                    let x0 = run.edges_pt.get(at).copied().unwrap_or(run.rect.x);
                    let x1 = run.edges_pt.get(end.min(units.len())).copied().unwrap_or(run.rect.x + run.rect.w);
                    let rect = RectPt { x: x0, y: run.rect.y, w: x1 - x0, h: run.rect.h };
                    let shown = units.get(at.min(units.len())..end.min(units.len())).unwrap_or_default();
                    hits.push(FindHit::Paged { index, rect, text: String::from_utf16_lossy(shown) });
                }
            }
        }
        Ok(hits)
    }

    fn outline(&self) -> Vec<OutlineItem> {
        // A tree that cannot be read gives no bookmarks
        let read = || read_outline(&self.doc, &Destinations::new(&self.doc, &self.page_index)).unwrap_or_default();
        self.outline.get_or_init(read).clone()
    }

    fn links(&self, page: u32) -> Vec<LinkRegion> {
        // A page that does not exist has no links
        let Ok(info) = self.page(page) else { return Vec::new() };
        let mut cache = self.cache.borrow_mut();
        // Link regions are worked out once per page and kept for a while
        if let Some((_, links)) = cache.links.iter().find(|l| l.0 == page) {
            return links.clone();
        }
        let dests = Destinations::new(&self.doc, &self.page_index);
        let links = page_links(&self.doc, info, &dests).unwrap_or_default();
        cache.links.push((page, links.clone()));
        if cache.links.len() > LINKS_CACHE {
            cache.links.remove(0);
        }
        links
    }
}

impl PdfHandle for Handle {
    fn set_view(&mut self, view: PdfView) {
        self.view = view;
    }
}
