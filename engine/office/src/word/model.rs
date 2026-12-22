//! The Word document model every Word-kind reader fills (`$SRC` `word/model.ts`). Units are points.
//!
//! Run styles are shared (`Arc`): adjacent text merges into one run only when it shares the style object, as in
//! `$SRC`, so a reader hands the same `Arc` to everything formatted by the same run.

use std::collections::BTreeMap;
use std::sync::Arc;

use vd_contracts::{FontFile, LinkRegion, TextRun, WarningCode, WordMode, WordView};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::scene::{SceneItem, UnderlineStyle};

use super::hyphenate::{HyphenSettings, Hyphenator};

/// A vector object drawn at the origin: primitives plus the text runs and links it placed.
#[derive(Clone, Debug, Default)]
pub struct VectorResult {
    pub items: Vec<SceneItem>,
    pub runs: Vec<TextRun>,
    pub links: Vec<LinkRegion>,
}

/// The document's hyphenation: its settings and the parsed patterns.
pub struct Hyph {
    pub settings: HyphenSettings,
    pub hyphenator: Hyphenator,
}

/// Where an object is drawn.
pub struct DrawAt {
    /// 0-based.
    pub page: u32,
    pub pages: u32,
    pub view: WordView,
    /// The page's number as PAGE shows it.
    pub page_text: Option<String>,
    pub hyph: Option<Arc<Hyph>>,
}

/// The view used where no page is known: print, no markup.
#[must_use]
pub fn plain_view() -> WordView {
    let paper = vd_contracts::PaperTheme::Light;
    WordView { mode: WordMode::Print, markup: false, field_codes: false, paper, web_width_pt: None }
}

/// Draws a vector object (chart, SmartArt, shapes, text boxes) into its box at the origin.
pub type VectorDraw = Arc<dyn Fn(&FontDb, Option<&DrawAt>) -> VectorResult + Send + Sync>;

/// The size of an object known only with font metrics (drop caps, equations).
#[derive(Clone, Copy, Debug, Default)]
pub struct Fitted {
    pub w: f64,
    pub h: f64,
    pub dx: f64,
    /// The part below the baseline.
    pub descent: f64,
}

pub type Fit = Arc<dyn Fn(&FontDb) -> Fitted + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VertAlign {
    Sup,
    Sub,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Revision {
    Ins,
    Del,
}

/// Character formatting after style resolution.
#[derive(Clone, Debug, PartialEq)]
pub struct RunStyle {
    pub font: String,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub caps: bool,
    pub color: Option<String>,
    pub highlight: Option<String>,
    pub vert: Option<VertAlign>,
    /// Tracked change this run belongs to (shown only with markup on).
    pub revision: Option<Revision>,
    /// Comment whose range covers this run.
    pub comment: Option<u32>,
    pub underline_style: Option<UnderlineStyle>,
    pub underline_color: Option<String>,
    /// Chooses the hyphenation patterns.
    pub lang: Option<String>,
    pub small_caps: bool,
    /// Extra space after every character; negative condenses.
    pub spacing: Option<f64>,
    /// Horizontal scale of the characters (1 = 100 %).
    pub scale: Option<f64>,
    /// Baseline shift, positive raises.
    pub raise: Option<f64>,
}

impl Default for RunStyle {
    fn default() -> Self {
        Self {
            // Word's default font and size
            font: "Calibri".to_owned(),
            size: 11.0,
            bold: false,
            italic: false,
            // No decoration or colour until a reader sets one
            underline: false,
            strike: false,
            caps: false,
            color: None,
            highlight: None,
            vert: None,
            revision: None,
            comment: None,
            underline_style: None,
            underline_color: None,
            lang: None,
            small_caps: false,
            // Unscaled, unspaced, on the baseline
            spacing: None,
            scale: None,
            raise: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelH {
    Page,
    Margin,
    Column,
    Paragraph,
    Character,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelV {
    Page,
    Margin,
    Paragraph,
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignH {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignV {
    Top,
    Center,
    Bottom,
}

/// Distances text keeps from a wrapping object.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wrap {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

/// Position of a floating (anchored) object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloatPos {
    pub rel_h: RelH,
    pub rel_v: RelV,
    pub x: f64,
    pub y: f64,
    pub align_h: Option<AlignH>,
    pub align_v: Option<AlignV>,
    pub behind: bool,
    /// Text wraps around the box; `None` lets text run over or under it.
    pub wrap: Option<Wrap>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    Line,
    Page,
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveField {
    Page,
    Pages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    Foot,
    End,
}

/// A picture: inline, or floating when `float` is set.
#[derive(Clone, Debug)]
pub struct Picture {
    pub w: f64,
    pub h: f64,
    pub mime: String,
    pub bytes: Arc<[u8]>,
    pub link: Option<Arc<str>>,
    pub float: Option<FloatPos>,
    pub crop: Option<vd_engine_base::scene::Crop>,
    pub flip_h: bool,
    pub flip_v: bool,
}

/// A chart or other drawing made of vector primitives, placed like a picture.
#[derive(Clone)]
pub struct VectorObject {
    pub w: f64,
    pub h: f64,
    pub draw: VectorDraw,
    pub link: Option<Arc<str>>,
    pub float: Option<FloatPos>,
    pub fit: Option<Fit>,
    /// A display equation: alone on its line, aligned within the text width.
    pub display: Option<AlignH>,
}

impl std::fmt::Debug for VectorObject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VectorObject {{ w: {}, h: {} }}", self.w, self.h)
    }
}

/// Inline content of a paragraph.
#[derive(Clone, Debug)]
pub enum Inline {
    Text {
        text: String,
        style: Arc<RunStyle>,
        link: Option<Arc<str>>,
    },
    Tab {
        style: Arc<RunStyle>,
    },
    Br {
        kind: BreakKind,
        style: Arc<RunStyle>,
    },
    Image(Picture),
    Vector(VectorObject),
    /// Field start: live fields have no stored result.
    FieldBegin {
        instr: String,
        live: Option<LiveField>,
        style: Arc<RunStyle>,
    },
    FieldEnd,
    NoteRef {
        num: u32,
        kind: NoteKind,
        style: Arc<RunStyle>,
    },
    /// A horizontal rule: `pct` of the text width, `h` tall.
    Rule {
        pct: f64,
        h: f64,
        color: String,
        align: AlignH,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabAlign {
    Left,
    Center,
    Right,
    Decimal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leader {
    None,
    Dot,
    Hyphen,
    Underscore,
    MiddleDot,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabStop {
    pub pos: f64,
    pub align: TabAlign,
    pub leader: Leader,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderStyle {
    Double,
    Dashed,
    Dotted,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BorderLine {
    pub color: String,
    pub width: f64,
    pub style: Option<BorderStyle>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParaBorders {
    pub top: Option<BorderLine>,
    pub bottom: Option<BorderLine>,
    pub left: Option<BorderLine>,
    pub right: Option<BorderLine>,
    pub between: Option<BorderLine>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BorderGroup {
    pub first: bool,
    pub last: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelSuffix {
    Tab,
    Space,
    Nothing,
}

/// A text frame: consecutive paragraphs with the same key share it.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub key: String,
    pub float: FloatPos,
    pub w: Option<f64>,
    pub h: Option<f64>,
    pub exact: bool,
}

/// Paragraph formatting after style resolution.
#[derive(Clone, Debug, PartialEq)]
pub struct ParaProps {
    pub align: Align,
    pub left: f64,
    pub right: f64,
    pub first_line: f64,
    pub before: f64,
    pub after: f64,
    pub line_mul: f64,
    pub line_exact: Option<f64>,
    pub line_at_least: Option<f64>,
    pub keep_next: bool,
    pub keep_lines: bool,
    pub page_break_before: bool,
    pub widow_control: bool,
    pub shade: Option<String>,
    pub heading: Option<u32>,
    pub label: Option<String>,
    pub tabs: Vec<TabStop>,
    pub borders: Option<ParaBorders>,
    /// Position in a run of paragraphs with the same borders, drawn as one box.
    pub border_group: Option<BorderGroup>,
    /// Formatting of the list label when it differs from the text.
    pub label_style: Option<Arc<RunStyle>>,
    /// What follows the list label; a tab when absent.
    pub label_suffix: Option<LabelSuffix>,
    pub suppress_line_numbers: bool,
    pub before_auto: bool,
    pub after_auto: bool,
    pub frame: Option<Arc<Frame>>,
    /// False when the paragraph ignores the section's document grid.
    pub snap_to_grid: bool,
    pub no_hyphens: bool,
    /// Right-to-left paragraph.
    pub bidi: bool,
    pub style: Option<String>,
    pub contextual: bool,
}

impl Default for ParaProps {
    fn default() -> Self {
        Self {
            // Left aligned, no indent or spacing, single lines
            align: Align::Left,
            left: 0.0,
            right: 0.0,
            first_line: 0.0,
            before: 0.0,
            after: 0.0,
            line_mul: 1.0,
            line_exact: None,
            line_at_least: None,
            // Free to break, with widow control as Word has it
            keep_next: false,
            keep_lines: false,
            page_break_before: false,
            widow_control: true,
            // No decoration, list label or tabs
            shade: None,
            heading: None,
            label: None,
            tabs: Vec::new(),
            borders: None,
            border_group: None,
            label_style: None,
            label_suffix: None,
            suppress_line_numbers: false,
            before_auto: false,
            after_auto: false,
            frame: None,
            // Snaps to a document grid, hyphenates, reads left to right
            snap_to_grid: true,
            no_hyphens: false,
            bidi: false,
            style: None,
            contextual: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Para {
    pub props: ParaProps,
    pub inlines: Vec<Inline>,
    pub bookmarks: Vec<String>,
    pub section_end: Option<Box<SectionProps>>,
}

/// A simple paragraph, as the readers without styles build it.
#[must_use]
pub fn para(inlines: Vec<Inline>, props: ParaProps) -> Block {
    Block::Para(Para { props, inlines, bookmarks: Vec::new(), section_end: None })
}

/// The line on each edge of a cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellEdges {
    pub top: Option<BorderLine>,
    pub bottom: Option<BorderLine>,
    pub left: Option<BorderLine>,
    pub right: Option<BorderLine>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellMargins {
    pub l: f64,
    pub t: f64,
    pub r: f64,
    pub b: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VMerge {
    Restart,
    Cont,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellVAlign {
    Center,
    Bottom,
}

/// `borders` is the on/off grid of readers without per-edge borders; `edges` wins when present.
#[derive(Clone, Debug, Default)]
pub struct TableCell {
    pub span: usize,
    pub vmerge: Option<VMerge>,
    pub shade: Option<String>,
    pub blocks: Vec<Block>,
    pub borders: bool,
    pub edges: Option<CellEdges>,
    pub margins: Option<CellMargins>,
    pub v_align: Option<CellVAlign>,
}

#[derive(Clone, Debug, Default)]
pub struct TableRow {
    pub cells: Vec<TableCell>,
    /// Repeats at the top of every page the table continues on.
    pub header: bool,
    pub cant_split: bool,
    pub height: Option<f64>,
    pub exact: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAlign {
    Center,
    Right,
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub grid: Vec<f64>,
    pub rows: Vec<TableRow>,
    pub borders: bool,
    pub indent: f64,
    pub align: Option<TableAlign>,
    pub float: Option<FloatPos>,
}

#[derive(Clone, Debug)]
// Blocks are moved rarely and walked often: a box per paragraph would only add indirection
#[allow(clippy::large_enum_variant)]
pub enum Block {
    Para(Para),
    Table(Table),
}

/// Header, footer and note content, shared by the pages that show it.
pub type Blocks = Arc<[Block]>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Columns {
    pub count: u32,
    pub space: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restart {
    Page,
    Section,
    Continuous,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineNumbering {
    pub start: i64,
    pub count_by: i64,
    pub distance: f64,
    pub restart: Restart,
}

/// A text watermark.
#[derive(Clone, Debug, PartialEq)]
pub struct Watermark {
    pub text: String,
    pub font: String,
    pub color: String,
    pub diagonal: bool,
    pub opacity: f64,
    pub size: Option<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageBorderEdge {
    pub line: BorderLine,
    /// Distance from the page edge or the text.
    pub space: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageBorders {
    pub from_page: bool,
    pub top: Option<PageBorderEdge>,
    pub bottom: Option<PageBorderEdge>,
    pub left: Option<PageBorderEdge>,
    pub right: Option<PageBorderEdge>,
}

/// Page setup of a section. The default is US Letter with one-inch margins.
#[derive(Clone, Debug)]
pub struct SectionProps {
    pub w: f64,
    pub h: f64,
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
    pub continuous: bool,
    pub columns: Columns,
    pub header: Option<Blocks>,
    pub footer: Option<Blocks>,
    pub first_header: Option<Blocks>,
    pub first_footer: Option<Blocks>,
    pub even_header: Option<Blocks>,
    pub even_footer: Option<Blocks>,
    pub title_pg: bool,
    pub header_dist: Option<f64>,
    pub footer_dist: Option<f64>,
    /// Line pitch of the document grid; lines snap to it.
    pub line_pitch: Option<f64>,
    pub page_start: Option<i64>,
    pub page_format: Option<String>,
    pub page_borders: Option<PageBorders>,
    pub line_numbers: Option<LineNumbering>,
}

impl Default for SectionProps {
    fn default() -> Self {
        Self {
            // US Letter with one-inch margins
            w: 612.0,
            h: 792.0,
            top: 72.0,
            bottom: 72.0,
            left: 72.0,
            right: 72.0,
            continuous: false,
            columns: Columns { count: 1, space: 36.0 },
            // No headers or footers
            header: None,
            footer: None,
            first_header: None,
            first_footer: None,
            even_header: None,
            even_footer: None,
            title_pg: false,
            header_dist: None,
            footer_dist: None,
            // No grid, numbering or page decoration
            line_pitch: None,
            page_start: None,
            page_format: None,
            page_borders: None,
            line_numbers: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub author: Option<String>,
    pub text: String,
}

/// A complete Word document.
#[derive(Clone, Debug, Default)]
pub struct WordModel {
    pub blocks: Vec<Block>,
    pub final_section: SectionProps,
    pub footnotes: BTreeMap<u32, Blocks>,
    pub endnotes: BTreeMap<u32, Blocks>,
    pub comments: BTreeMap<u32, Comment>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub warnings: Vec<(WarningCode, u32)>,
    /// Font families the document asks for.
    pub fonts: Vec<String>,
    pub source_format: String,
    /// The reader decrypted the file itself (legacy formats).
    pub encrypted: bool,
    pub watermark: Option<Watermark>,
    pub even_and_odd: bool,
    /// The body shows the page count, which is known only after pagination.
    pub body_page_count: bool,
    pub hyphenation: Option<HyphenSettings>,
    pub background: Option<String>,
    /// Fonts embedded in the document, loaded for this document only.
    pub embedded_fonts: Vec<FontFile>,
}
