//! Which documents are paged, and their page count and size without branching on the kind everywhere (`$SRC`
//! `paged-view/handles.ts`).

use vd_contracts::{EngineDocument, EngineError, SizePt};

/// True for Word, PDF, vector and design: pages of positioned text.
#[must_use]
pub fn is_text_paged(document: &EngineDocument) -> bool {
    !matches!(document, EngineDocument::Slides(_) | EngineDocument::Sheet(_))
}

/// True for every document shown as pages or slides (all but sheets).
#[must_use]
pub fn is_paged(document: &EngineDocument) -> bool {
    !matches!(document, EngineDocument::Sheet(_))
}

/// Pages or slides of a paged document; `None` for a sheet.
#[must_use]
pub fn page_count_of(document: &EngineDocument) -> Option<u32> {
    // Slides count slides; the others count pages
    match document {
        // Sheets have cells, not pages
        EngineDocument::Word(h) => Some(h.page_count()),
        EngineDocument::Pdf(h) => Some(h.page_count()),
        EngineDocument::Vector(h) => Some(h.page_count()),
        EngineDocument::Design(h) => Some(h.page_count()),
        EngineDocument::Slides(h) => Some(h.slide_count()),
        EngineDocument::Sheet(_) => None,
    }
}

/// Size in points of page or slide `index`; `None` for a sheet, an error for a page past the end.
#[must_use]
pub fn page_size_of(document: &EngineDocument, index: u32) -> Option<Result<SizePt, EngineError>> {
    // Slides share one size; the other pages have their own
    match document {
        // The handle refuses an index past the end
        EngineDocument::Word(h) => Some(h.page_size(index)),
        EngineDocument::Pdf(h) => Some(h.page_size(index)),
        EngineDocument::Vector(h) => Some(h.page_size(index)),
        EngineDocument::Design(h) => Some(h.page_size(index)),
        EngineDocument::Slides(h) => Some(Ok(h.slide_size())),
        EngineDocument::Sheet(_) => None,
    }
}
