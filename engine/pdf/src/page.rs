//! The page tree with inherited attributes, boxes, /Rotate and /UserUnit.
// Ported: $SRC packages/engine-ts/src/pdf/page.ts

use std::sync::Arc;

use vd_contracts::EngineError;

use crate::document::PdfDocument;
use crate::geometry::Matrix;
use crate::objects::PdfDict;

/// A page with its inherited attributes resolved.
#[derive(Clone, Debug)]
pub struct PdfPageInfo {
    pub dict: Arc<PdfDict>,
    pub num: i64,
    pub resources: Option<Arc<PdfDict>>,
    pub crop_box: [f64; 4],
    pub rotate: u16,
    pub user_unit: f64,
    pub width: f64,
    pub height: f64,
    pub matrix: Matrix,
}

/// The pages in order, and whether the cap cut the walk short.
pub fn collect_pages(doc: &PdfDocument, max_pages: u32) -> Result<(Vec<PdfPageInfo>, bool), EngineError> {
    todo!()
}
