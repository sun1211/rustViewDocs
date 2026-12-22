//! The `PdfHandle` over an open document: info, warnings and page sizes. Rendering joins with the interpreter; text,
//! find, outline and links with the text step. Until then rendering answers with a typed error and the rest is empty.
// Ported: $SRC packages/engine-ts/src/pdf/handle.ts

use vd_contracts::{
    AreaRenderRequest, Bitmap, CancelToken, DocumentInfo, DocumentKind, EngineError, FindHit, FindOptions, HandleBase,
    Hit, LinkRegion, OutlineItem, PageRect, PageRenderRequest, PagedHandle, PaperTheme, PdfHandle, PdfView, PointPt,
    Pos, SizePt, TextRun, Warning, WarningCode,
};

use crate::document::PdfDocument;
use crate::objects::{entry, text_of};
use crate::page::{PdfPageInfo, collect_pages};

struct Handle {
    doc: PdfDocument,
    info: DocumentInfo,
    pages: Vec<PdfPageInfo>,
    /// The page walk stopped at the cap.
    truncated: bool,
    view: PdfView,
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
pub(crate) fn create_pdf_handle(doc: PdfDocument) -> Result<Box<dyn PdfHandle>, EngineError> {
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
    Ok(Box::new(Handle { doc, info, pages, truncated, view }))
}

/// Rendering is not part of the reader yet.
fn no_render() -> EngineError {
    EngineError::UnsupportedOnPlatform { feature: "pdf-render".into() }
}

impl Handle {
    /// The page record; an index from outside is checked here.
    fn page(&self, index: u32) -> Result<&PdfPageInfo, EngineError> {
        let page = usize::try_from(index).ok().and_then(|i| self.pages.get(i));
        page.ok_or_else(|| EngineError::Validation { field: "page".into() })
    }
}

impl Handle {
    /// What both render calls answer until the interpreter exists.
    fn refuse_render(&self, page: u32, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        // Cancellation and the page index are answered before anything else
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        self.page(page)?;
        Err(no_render())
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
        warnings
    }

    /// Fonts are looked at once the font reader exists.
    fn missing_fonts(&self) -> Vec<String> {
        Vec::new()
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
        self.refuse_render(request.page, cancel)
    }

    fn render_area(&self, request: &AreaRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.refuse_render(request.page, cancel)
    }

    fn hit_test(&self, _page: u32, _point: PointPt) -> Option<Hit> {
        None
    }

    fn selection_rects(&self, _from: Pos, _to: Pos) -> Vec<PageRect> {
        Vec::new()
    }

    fn text_runs(&self, _page: u32) -> Vec<TextRun> {
        Vec::new()
    }

    fn text(&self, _range: Option<(Pos, Pos)>) -> String {
        String::new()
    }

    fn find(&self, _query: &str, _options: &FindOptions, _cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        Err(EngineError::UnsupportedOnPlatform { feature: "pdf-find".into() })
    }

    fn outline(&self) -> Vec<OutlineItem> {
        Vec::new()
    }

    fn links(&self, _page: u32) -> Vec<LinkRegion> {
        Vec::new()
    }
}

impl PdfHandle for Handle {
    fn set_view(&mut self, view: PdfView) {
        self.view = view;
    }
}
