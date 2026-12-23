//! Models shared by all document kinds (`$SRC` `domain/models.ts`). Pure data.

use crate::units::RectPt;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The six document kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DocumentKind {
    Word,
    Sheet,
    Slides,
    Pdf,
    Vector,
    Design,
}

/// RGBA with straight (not premultiplied) alpha, row-major, 4 bytes per pixel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

/// Paper colour scheme used when rendering pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaperTheme {
    #[default]
    Light,
    Dark,
    Sepia,
}

/// The app has exactly these two themes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppTheme {
    Light,
    Dark,
}

/// What a reader skipped or approximated; the UI translates the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WarningCode {
    ImageSkipped,
    ObjectNotDrawn,
    ChartNotDrawn,
    PartMissing,
    SheetSkipped,
    PagesTruncated,
    FontsSubstituted,
    EffectNotDrawn,
    FeatureNotSupported,
    Repaired,
    FontNotLoaded,
}

/// One reader warning; `count` adds up repeats, so a document reports each code once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warning {
    pub code: WarningCode,
    pub count: u32,
}

/// Metadata of an open document. Title and author are document content: never logged.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentInfo {
    pub kind: DocumentKind,
    /// Lowercase extension-like id ("docx", "xls", "csv").
    pub source_format: String,
    pub encrypted: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub author: Option<String>,
}

/// A step a link can take in a slide show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShowAction {
    Next,
    Previous,
    First,
    Last,
    EndShow,
}

/// Where a link leads. Internal targets are navigated in the app; `Url` goes through the link policy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum LinkTarget {
    Url {
        url: String,
    },
    Page {
        page: u32,
    },
    Slide {
        slide: u32,
    },
    Bookmark {
        name: String,
    },
    Action {
        action: ShowAction,
    },
    Cell {
        sheet: String,
        #[serde(rename = "ref")]
        reference: String,
    },
}

/// A clickable region on a page or slide.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkRegion {
    pub rect: RectPt,
    pub target: LinkTarget,
}

/// The turn of rotated or vertical text: `deg` clockwise about (cx, cy) in page points.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextTurn {
    pub deg: f64,
    pub cx: f64,
    pub cy: f64,
}

/// A run of text with a boundary per character, for selection, copy and accessibility.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextRun {
    pub rect: RectPt,
    pub text: String,
    /// x of each character boundary in points: UTF-16 length + 1 values, ascending.
    pub edges_pt: Vec<f64>,
    /// When present, `rect` and `edges_pt` are in the run's own unturned frame.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub turn: Option<TextTurn>,
}

/// A text position: run index on a page or slide, and a UTF-16 offset in that run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pos {
    pub page: u32,
    pub run: u32,
    pub offset: u32,
}

/// What is under a point.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub pos: Option<Pos>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub link: Option<LinkRegion>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub shape_id: Option<u32>,
}

/// What an outline entry points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutlineKind {
    Page,
    Slide,
    Sheet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineTarget {
    pub kind: OutlineKind,
    pub index: u32,
}

/// One entry of an outline (headings, slide titles and sections, sheet tabs).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineItem {
    pub title: String,
    pub level: u32,
    pub target: OutlineTarget,
    pub children: Vec<OutlineItem>,
}

/// Options for find.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FindOptions {
    pub match_case: bool,
    pub whole_word: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_results: Option<u32>,
}

/// A search hit: on a page or slide, or in a sheet cell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum FindHit {
    Paged { index: u32, rect: RectPt, text: String },
    Cell { sheet: u32, row: u32, col: u32, text: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FontStyle {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

/// A font the engine may use; TrueType or OpenType bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFile {
    pub id: String,
    pub family: String,
    pub style: FontStyle,
    pub bytes: Arc<[u8]>,
}

/// The engine's content sniff.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineDetection {
    pub kind: DocumentKind,
    pub format: String,
    pub encrypted: bool,
}

/// Named limits for hostile input; the defaults per platform live in `formats`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenLimits {
    /// Hard cap on the file size.
    pub max_file_bytes: u64,
    /// Above this the user confirms first.
    pub soft_file_bytes: u64,
    pub max_open_millis: u64,
    pub max_pages: u32,
    pub max_bitmap_side: u32,
    pub max_render_scale: f64,
    pub max_cell_window: u64,
    pub max_search_results: u32,
    pub max_media_bytes: u64,
    pub max_zip_entries: u32,
    pub max_part_bytes: u64,
    pub max_total_bytes: u64,
    pub max_compression_ratio: f64,
    pub max_xml_depth: u32,
    pub max_xml_nodes: u64,
    /// Bytes of decoded pictures the engine keeps, one budget for all documents.
    pub max_decoded_image_bytes: u64,
}

/// How pages are arranged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PageLayoutMode {
    #[default]
    Continuous,
    Single,
    Facing,
}

/// Saved view preferences; no document content.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewSettings {
    pub zoom: f64,
    pub layout: PageLayoutMode,
    pub paper: PaperTheme,
    /// Absent until the first launch resolved it from the system.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub app_theme: Option<AppTheme>,
    pub show_markup: bool,
    pub show_field_codes: bool,
    pub show_gridlines: bool,
    pub show_formulas: bool,
    pub show_sidebar: bool,
    pub show_status_bar: bool,
}

/// A recent file: display name and an opaque source id, never content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFile {
    pub name: String,
    pub source_id: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub kind: Option<DocumentKind>,
    /// Milliseconds since the Unix epoch.
    pub opened_at: i64,
}
