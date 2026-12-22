//! `$SRC` `paged-view/handles.ts` on documents: two opened by the real engine, one sheet stand-in (the engine of
//! this step opens no sheet).

use std::sync::Arc;
use vd_contracts::{
    CancelToken, CellInfo, CellRange, CellView, CivilDateTime, DocumentEngine, DocumentInfo, DocumentKind,
    EngineDocument, EngineError, EngineOpenRequest, FindHit, FindOptions, HandleBase, OutlineItem, SheetGeometry,
    SheetHandle, SheetObjects, SheetSummary, SizePt, StyleRecord, Warning,
};
use vd_engine::RustEngine;
use vd_formats::{LimitsProfile, limits_for};
use vd_paged_view::handles::{is_paged, is_text_paged, page_count_of, page_size_of};

fn open(name: &str, bytes: &[u8]) -> Result<EngineDocument, EngineError> {
    // A fixed date and the desktop limits: nothing depends on the clock
    let today = CivilDateTime { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0 };
    let limits = limits_for(LimitsProfile::Desktop);
    let request = EngineOpenRequest { name: name.into(), bytes: Arc::from(bytes), password: None, limits, today };
    RustEngine::new().open(request, &CancelToken::default())
}

#[test]
fn a_text_document_is_paged_text_with_its_own_page_sizes() {
    let doc = open("a.txt", b"hello").expect("a text file opens");
    assert!(is_paged(&doc) && is_text_paged(&doc));
    assert_eq!(page_count_of(&doc), Some(1));
    let size = page_size_of(&doc, 0).expect("paged").expect("page 0");
    assert!(size.w > 0.0 && size.h > size.w);
    // One past the last page is the engine's error, not a made-up size
    assert!(page_size_of(&doc, 1).expect("paged").is_err());
}

#[test]
fn slides_are_paged_but_not_text_paged_and_share_one_size() {
    // A deck of the corpus
    let bytes = include_bytes!("../../../fixtures/corpus/slides/Pitch deck-2f55b89b.pptx");
    let doc = open("deck.pptx", bytes).expect("the deck opens");
    // Paged, but its pages are slides and not pages of text
    assert!(is_paged(&doc) && !is_text_paged(&doc));
    let EngineDocument::Slides(slides) = &doc else { panic!("a deck") };
    assert_eq!(page_count_of(&doc), Some(slides.slide_count()));
    let size: SizePt = page_size_of(&doc, 0).expect("paged").expect("size");
    assert_eq!(size, slides.slide_size());
}

/// A sheet handle with nothing in it: only its kind matters here.
struct Sheet(DocumentInfo);

impl HandleBase for Sheet {
    fn kind(&self) -> DocumentKind {
        DocumentKind::Sheet
    }
    fn info(&self) -> &DocumentInfo {
        &self.0
    }
    fn warnings(&self) -> Vec<Warning> {
        Vec::new()
    }
    fn missing_fonts(&self) -> Vec<String> {
        Vec::new()
    }
}

impl SheetHandle for Sheet {
    fn sheets(&self) -> &[SheetSummary] {
        &[]
    }
    fn styles(&self) -> Vec<StyleRecord> {
        Vec::new()
    }
    fn geometry(&self, _: u32) -> Result<SheetGeometry, EngineError> {
        Err(EngineError::Cancelled)
    }
    fn window(&self, _: u32, _: CellRange) -> Result<Vec<CellView>, EngineError> {
        Err(EngineError::Cancelled)
    }
    fn objects(&self, _: u32) -> Result<SheetObjects, EngineError> {
        Err(EngineError::Cancelled)
    }
    fn cell_info(&self, _: u32, _: u32, _: u32) -> Result<CellInfo, EngineError> {
        Err(EngineError::Cancelled)
    }
    fn find(&self, _: &str, _: &FindOptions, _: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        Ok(Vec::new())
    }
    fn outline(&self) -> Vec<OutlineItem> {
        Vec::new()
    }
}

#[test]
fn a_sheet_is_not_paged_and_has_no_page_count_or_size() {
    // The kind alone decides
    // No handle method is called
    let info = DocumentInfo {
        kind: DocumentKind::Sheet,
        source_format: "xlsx".into(),
        encrypted: false,
        title: None,
        author: None,
    };
    let doc = EngineDocument::Sheet(Box::new(Sheet(info)));
    assert!(!is_paged(&doc) && !is_text_paged(&doc));
    assert_eq!(page_count_of(&doc), None);
    assert!(page_size_of(&doc, 0).is_none());
}
