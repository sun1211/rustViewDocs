//! Which documents are paged, and their page count and size without branching on the kind everywhere (`$SRC`
//! `paged-view/handles.ts`).

use vd_contracts::{EngineDocument, EngineError, SizePt};

/// True for Word, PDF, vector and design: pages of positioned text.
#[must_use]
pub fn is_text_paged(document: &EngineDocument) -> bool {
    todo!()
}

/// True for every document shown as pages or slides (all but sheets).
#[must_use]
pub fn is_paged(document: &EngineDocument) -> bool {
    todo!()
}

/// Pages or slides of a paged document; `None` for a sheet.
#[must_use]
pub fn page_count_of(document: &EngineDocument) -> Option<u32> {
    todo!()
}

/// Size in points of page or slide `index`; `None` for a sheet, an error for a page past the end.
#[must_use]
pub fn page_size_of(document: &EngineDocument, index: u32) -> Option<Result<SizePt, EngineError>> {
    todo!()
}
