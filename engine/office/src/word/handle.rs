//! `WordHandle` over the layout (`$SRC` `word/handle.ts`): bitmaps, view switching, hit testing, selection, text,
//! find. Layout is lazy and redone when the view changes what it depends on.

use std::sync::{Arc, OnceLock};

use vd_contracts::{
    AreaRenderRequest, Bitmap, CancelToken, DocumentInfo, DocumentKind, EngineError, FindHit, FindOptions, HandleBase,
    Hit, LinkRegion, OutlineItem, OutlineKind, OutlineTarget, PageRect, PageRenderRequest, PagedHandle, PaperTheme,
    PointPt, Pos, RectPt, SizePt, TextRun, Warning, WarningCode, WordHandle, WordMode, WordView,
};
use vd_doc_rules::find::{find_in_text, normalize_query};
use vd_doc_rules::outline::{FlatHeading, build_outline_tree};
use vd_doc_rules::selection::{position_at, selection_rects, selection_text};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::scene::{BoxPt, ImageCache, RenderError, RenderOptions, rasterise_scene};

use super::layout::{LayoutResult, PageResult, layout};
use super::model::{Block, Inline, Revision, WordModel};

/// What a handle shares with its engine.
pub struct WordDeps {
    pub fonts: Arc<FontDb>,
    pub images: ImageCache,
    pub max_pages: u32,
    pub encrypted: bool,
}

struct Handle {
    model: WordModel,
    deps: WordDeps,
    view: WordView,
    laid: OnceLock<LayoutResult>,
    info: DocumentInfo,
    missing: Vec<String>,
    /// Before a layout exists, and once it does (truncation is only known then).
    warnings: Vec<Warning>,
    truncated_warnings: Vec<Warning>,
}

/// Creates the Word handle.
#[must_use]
pub fn create_word_handle(model: WordModel, deps: WordDeps) -> Box<dyn WordHandle> {
    // Fonts the document asks for that no registered face covers
    let missing = deps.fonts.missing(model.fonts.iter().map(String::as_str));
    // Empty title and author are absent, as in the reference
    let info = DocumentInfo {
        kind: DocumentKind::Word,
        source_format: model.source_format.clone(),
        encrypted: deps.encrypted || model.encrypted,
        title: model.title.clone().filter(|t| !t.is_empty()),
        author: model.author.clone().filter(|a| !a.is_empty()),
    };
    // Reader warnings, then what layout and font substitution add
    let reader: Vec<Warning> = model.warnings.iter().map(|&(code, count)| Warning { code, count }).collect();
    let substituted = u32::try_from(missing.len()).unwrap_or(u32::MAX);
    let fonts = (substituted > 0).then_some(Warning { code: WarningCode::FontsSubstituted, count: substituted });
    let cut = Warning { code: WarningCode::PagesTruncated, count: 1 };
    let warnings: Vec<_> = reader.iter().cloned().chain(fonts).collect();
    let truncated_warnings = reader.into_iter().chain([cut]).chain(fonts).collect();
    let paper = PaperTheme::Light;
    let view = WordView { mode: WordMode::Print, markup: true, field_codes: false, paper, web_width_pt: None };
    Box::new(Handle { model, deps, view, laid: OnceLock::new(), info, missing, warnings, truncated_warnings })
}

/// Plain text of blocks: paragraphs on lines, tables cell by cell, deleted text left out.
fn plain(blocks: &[Block], out: &mut Vec<String>) {
    // The model is walked, not the layout: wrapped lines stay one line of text
    for block in blocks {
        match block {
            // Only what a reader of the page would see
            Block::Para(p) => {
                let parts = p.inlines.iter().map(|i| match i {
                    Inline::Text { text, style, .. } if style.revision != Some(Revision::Del) => text.as_str(),
                    Inline::Tab { .. } => "\t",
                    Inline::Br { .. } => "\n",
                    _ => "",
                });
                out.push(parts.collect());
            }
            // Cells in reading order: row by row, left to right
            Block::Table(t) => {
                for cell in t.rows.iter().flat_map(|r| &r.cells) {
                    plain(&cell.blocks, out);
                }
            }
        }
    }
}

impl Handle {
    fn get(&self) -> &LayoutResult {
        self.laid.get_or_init(|| layout(&self.model, &self.deps.fonts, self.view, self.deps.max_pages))
    }

    /// Indices from outside are checked here.
    fn page(&self, index: u32) -> Result<&PageResult, EngineError> {
        let page = usize::try_from(index).ok().and_then(|i| self.get().pages.get(i));
        page.ok_or_else(|| EngineError::Validation { field: "page".into() })
    }

    fn runs(&self, index: u32) -> Vec<TextRun> {
        self.page(index).map(|p| p.runs.clone()).unwrap_or_default()
    }

    /// A position past the last page is the start of the one after it, so a walk over pages stays bounded.
    fn clamped(&self, p: Pos) -> Pos {
        let count = self.page_count();
        if p.page < count { p } else { Pos { page: count, run: 0, offset: 0 } }
    }

    fn raster(&self, page: u32, scale: f64, area: Option<RectPt>, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        // A tile is the same scene seen through a smaller window
        let area = area.map(|a| BoxPt { x: a.x, y: a.y, w: a.w, h: a.h });
        // The view's paper theme and the caller's cancel token
        let options = RenderOptions { area, paper: self.view.paper, cancel: Some(cancel), ..RenderOptions::at(scale) };
        let scene = &self.page(page)?.scene;
        rasterise_scene(scene, &options, &self.deps.fonts, &self.deps.images).map_err(|e| match e {
            RenderError::Cancelled => EngineError::Cancelled,
            RenderError::TooLarge => EngineError::OutOfMemory,
        })
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // The decoded pictures of this document go back to the shared budget at once
        self.deps.images.release();
    }
}

impl HandleBase for Handle {
    fn kind(&self) -> DocumentKind {
        DocumentKind::Word
    }

    fn info(&self) -> &DocumentInfo {
        &self.info
    }

    fn warnings(&self) -> Vec<Warning> {
        let truncated = self.laid.get().is_some_and(|l| l.truncated);
        if truncated { self.truncated_warnings.clone() } else { self.warnings.clone() }
    }

    fn missing_fonts(&self) -> Vec<String> {
        self.missing.clone()
    }
}

/// The text between two UTF-16 offsets.
pub(crate) fn units(text: &str, from: usize, to: usize) -> String {
    let taken: Vec<u16> = text.encode_utf16().skip(from).take(to.saturating_sub(from)).collect();
    String::from_utf16_lossy(&taken)
}

impl PagedHandle for Handle {
    fn page_count(&self) -> u32 {
        u32::try_from(self.get().pages.len()).unwrap_or(u32::MAX)
    }

    fn page_size(&self, index: u32) -> Result<SizePt, EngineError> {
        let scene = &self.page(index)?.scene;
        Ok(SizePt { w: scene.width, h: scene.height })
    }

    fn render(&self, request: &PageRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.raster(request.page, request.scale, None, cancel)
    }

    fn render_area(&self, request: &AreaRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.raster(request.page, request.scale, Some(request.area), cancel)
    }

    fn hit_test(&self, page: u32, point: PointPt) -> Option<Hit> {
        let found = self.page(page).ok()?;
        // Links take priority over text positions
        let inside = |l: &&LinkRegion| {
            let r = l.rect;
            point.x >= r.x && point.x <= r.x + r.w && point.y >= r.y && point.y <= r.y + r.h
        };
        let link = found.links.iter().find(inside).cloned();
        // The nearest character on the page, if any
        let pos = position_at(page, &found.runs, point);
        (link.is_some() || pos.is_some()).then_some(Hit { pos, link, shape_id: None })
    }

    fn selection_rects(&self, from: Pos, to: Pos) -> Vec<PageRect> {
        selection_rects(self.clamped(from), self.clamped(to), &|i| self.runs(i))
    }

    fn text_runs(&self, page: u32) -> Vec<TextRun> {
        self.runs(page)
    }

    fn text(&self, range: Option<(Pos, Pos)>) -> String {
        // A range uses the laid-out runs; none gives the whole document in reading order
        if let Some((from, to)) = range {
            return selection_text(self.clamped(from), self.clamped(to), &|i| self.runs(i));
        }
        let mut out = Vec::new();
        plain(&self.model.blocks, &mut out);
        out.join("\n")
    }

    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        let mut hits = Vec::new();
        // No limit given means every hit
        let max = options.max_results.map_or(usize::MAX, |m| usize::try_from(m).unwrap_or(usize::MAX));
        let length = normalize_query(query).encode_utf16().count();
        for (index, page) in (0u32..).zip(&self.get().pages) {
            if cancel.is_cancelled() {
                return Err(EngineError::Cancelled);
            }
            // Exact rectangles from the character edges of each line
            for run in &page.runs {
                for at in find_in_text(&run.text, query, options) {
                    if hits.len() >= max {
                        return Ok(hits);
                    }
                    // A hit may reach the last edge but never past it
                    let end = at.saturating_add(length);
                    let x0 = run.edges_pt.get(at).copied().unwrap_or(run.rect.x);
                    let last = run.edges_pt.len().saturating_sub(1);
                    let x1 = run.edges_pt.get(end.min(last)).copied().unwrap_or(run.rect.x + run.rect.w);
                    let rect = RectPt { x: x0, y: run.rect.y, w: x1 - x0, h: run.rect.h };
                    hits.push(FindHit::Paged { index, rect, text: units(&run.text, at, end) });
                }
            }
        }
        Ok(hits)
    }

    fn outline(&self) -> Vec<OutlineItem> {
        // Every heading points at the page it was placed on
        let flat: Vec<FlatHeading> = self
            .get()
            .headings
            .iter()
            .map(|h| FlatHeading {
                title: h.title.clone(),
                level: h.level,
                target: OutlineTarget { kind: OutlineKind::Page, index: h.page },
            })
            .collect();
        // Levels nest the headings into a tree
        build_outline_tree(&flat)
    }

    fn links(&self, page: u32) -> Vec<LinkRegion> {
        self.page(page).map(|p| p.links.clone()).unwrap_or_default()
    }
}

impl WordHandle for Handle {
    fn set_view(&mut self, view: WordView) -> Result<(), EngineError> {
        // Only fields layout depends on force a new one (paper only changes pixels)
        let old = self.view;
        if view.mode != old.mode
            || view.markup != old.markup
            || view.field_codes != old.field_codes
            || view.web_width_pt != old.web_width_pt
        {
            self.laid = OnceLock::new();
        }
        // The paper theme is read at raster time
        self.view = view;
        Ok(())
    }
}
