//! Sheet data (`$SRC` `domain/sheet.ts`). Geometry is in CSS pixels; names and texts are document content.

use crate::draw::Drawing;
use crate::units::RectCss;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SheetVisibility {
    Visible,
    Hidden,
    VeryHidden,
}

/// A sheet tab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetSummary {
    pub name: String,
    pub visibility: SheetVisibility,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub tab_color: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BorderEdge {
    pub style: String,
    pub color: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Borders {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub left: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub right: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub top: Option<BorderEdge>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub bottom: Option<BorderEdge>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellFont {
    pub name: String,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: String,
    pub strike: bool,
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellAlign {
    pub h: String,
    pub v: String,
    pub wrap: bool,
    pub shrink: bool,
    pub indent: f64,
    pub rotation: f64,
}

/// A deduplicated cell style; cells refer to it by id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleRecord {
    pub font: CellFont,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub fill: Option<String>,
    pub borders: Borders,
    pub align: CellAlign,
    pub num_fmt: String,
}

/// An inclusive range of 0-based cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellRange {
    pub first_row: u32,
    pub first_col: u32,
    pub last_row: u32,
    pub last_col: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Freeze {
    pub rows: u32,
    pub cols: u32,
}

/// Sizes cover the used area; beyond it the defaults apply.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetGeometry {
    pub col_widths_css: Vec<f32>,
    pub row_heights_css: Vec<f32>,
    pub default_col_width_css: f64,
    pub default_row_height_css: f64,
    pub hidden_cols: Vec<u32>,
    pub hidden_rows: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub freeze: Option<Freeze>,
    pub merges: Vec<CellRange>,
    pub show_gridlines: bool,
    pub show_headings: bool,
    pub right_to_left: bool,
    pub zoom: f64,
    pub used_rows: u32,
    pub used_cols: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CfBar {
    pub frac: f64,
    pub color: String,
    pub gradient: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfIcon {
    pub set: String,
    pub index: u32,
}

/// Conditional-format look of one cell.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CfLook {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar: Option<CfBar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<CfIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_value: Option<bool>,
}

/// What the painter needs for one non-empty or styled cell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellView {
    pub row: u32,
    pub col: u32,
    /// Display text after number formatting.
    pub text: String,
    /// Right-aligned by default (numbers and dates).
    pub numeric: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub color: Option<String>,
    pub style_id: u32,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub cf: Option<CfLook>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub error: Option<String>,
}

/// A drawn object of a sheet, by its place in [`SheetObjects`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SheetPicture {
    Chart(u32),
    Image(u32),
}

/// Read-only details of one cell.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellInfo {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub formula: Option<String>,
    pub raw: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetChart {
    pub rect: RectCss,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub title: Option<String>,
    pub drawing: Drawing,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetImage {
    pub rect: RectCss,
    pub mime: String,
    pub bytes: Arc<[u8]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetComment {
    pub row: u32,
    pub col: u32,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub author: Option<String>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetLink {
    pub row: u32,
    pub col: u32,
    pub target: String,
    pub internal: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub tooltip: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SparklineKind {
    Line,
    Column,
    Winloss,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sparkline {
    pub row: u32,
    pub col: u32,
    pub kind: SparklineKind,
    pub values: Vec<f64>,
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetTable {
    pub name: String,
    pub range: CellRange,
    pub header_row: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub style: Option<String>,
}

/// The outline level of one grouped row or column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineLine {
    pub index: u32,
    pub level: u32,
    pub collapsed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetOutline {
    pub rows: Vec<OutlineLine>,
    pub cols: Vec<OutlineLine>,
}

/// Objects anchored on a sheet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetObjects {
    pub charts: Vec<SheetChart>,
    pub images: Vec<SheetImage>,
    pub comments: Vec<SheetComment>,
    pub links: Vec<SheetLink>,
    pub sparklines: Vec<Sparkline>,
    pub tables: Vec<SheetTable>,
    pub auto_filters: Vec<CellRange>,
    pub outline: SheetOutline,
}
