//! Render requests and view choices (`$SRC` `domain/word.ts`, `domain/pdf.ts`).

use crate::models::PaperTheme;
use crate::units::RectPt;
use serde::{Deserialize, Serialize};

/// How a Word document is laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WordMode {
    Print,
    Web,
    Read,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordView {
    pub mode: WordMode,
    /// Show tracked changes and comments, or the result only.
    pub markup: bool,
    /// Show field codes instead of field results.
    pub field_codes: bool,
    pub paper: PaperTheme,
    /// Width for web mode.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub web_width_pt: Option<f64>,
}

/// PDF, vector and design pages never re-flow: the paper is the only view choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfView {
    pub paper: PaperTheme,
}

/// A whole page at `scale` device pixels per point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageRenderRequest {
    pub page: u32,
    pub scale: f64,
}

/// A rectangle of a page (a tile for high zoom).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AreaRenderRequest {
    pub page: u32,
    pub scale: f64,
    pub area: RectPt,
}
