//! Word layout: blocks → line units → pages, or one continuous page in web view (`$SRC` `word/layout.ts`). Units
//! are points.

mod atoms;
mod boxes;
mod decorate;
mod draw;
mod lines;
mod paginate;
mod table;

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use vd_contracts::{LinkRegion, TextRun, WordMode, WordView};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::js;
use vd_engine_base::scene::{FontSpec, Scene, SceneItem};

use super::hyphenate::Hyphenator;
use super::model::{Block, Hyph, Inline, Para, RunStyle, VertAlign, WordModel};

pub use boxes::{LinkedBox, TextBody, VAnchor, layout_linked_box, layout_text_box, measure_blocks, moved};
use lines::Line;
use table::Row;

/// One laid-out page.
#[derive(Clone, Debug)]
pub struct PageResult {
    pub scene: Scene,
    pub links: Vec<LinkRegion>,
    pub runs: Vec<TextRun>,
}

/// A heading for the outline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub title: String,
    pub level: u32,
    pub page: u32,
}

#[derive(Clone, Debug)]
pub struct LayoutResult {
    pub pages: Vec<PageResult>,
    pub headings: Vec<Heading>,
    pub anchors: HashMap<String, u32>,
    pub truncated: bool,
}

/// Where drawn things go for one page.
#[derive(Default)]
struct Sink {
    items: Vec<SceneItem>,
    behind: Vec<SceneItem>,
    links: Vec<LinkRegion>,
    runs: Vec<TextRun>,
    marks: Vec<String>,
    /// Comment id and the y of the line that shows it.
    comments: Vec<(u32, f64)>,
    page: u32,
    pages: u32,
    /// The page's number as PAGE shows it.
    page_text: Option<String>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum BreakAfter {
    #[default]
    None,
    Page,
    Column,
}

/// Line position within its paragraph (widow/orphan control and keep-lines).
#[derive(Clone, Copy)]
struct ParaPos {
    id: u64,
    line: usize,
    lines: usize,
    widow: bool,
    keep_lines: bool,
}

/// What a unit draws when the paginator places it.
#[derive(Default)]
enum Draw<'m> {
    #[default]
    Nothing,
    /// The rule above the endnotes.
    Separator,
    Line(Box<LineDraw<'m>>),
    Row(Box<Row<'m>>),
}

struct LineDraw<'m> {
    para: &'m Para,
    line: Line,
    width: f64,
    line_height: f64,
    first: bool,
    last: bool,
    before: f64,
    after: f64,
    border_top: f64,
    border_bottom: f64,
    pitch: f64,
    /// Laid out without wrap boxes, so it can be laid out again around them.
    can_relayout: bool,
}

/// A unit of page flow: a line, a table row, a separator.
#[derive(Default)]
struct Unit<'m> {
    h: f64,
    keep_next: bool,
    break_before: bool,
    break_after: BreakAfter,
    heading: Option<(String, u32)>,
    footnotes: Vec<u32>,
    para: Option<ParaPos>,
    /// The table's id and whether this is one of its header rows.
    table: Option<(u64, bool)>,
    floats: Vec<Inline>,
    /// Where the baseline sits below the unit's top, and whether numbering skips the line.
    line_number: Option<(f64, bool)>,
    draw: Draw<'m>,
}

type Units<'m> = Vec<Rc<Unit<'m>>>;

/// Builds the layout of blocks at a width; `paginate` places them on pages.
pub struct WordLayout<'f> {
    fonts: &'f FontDb,
    view: WordView,
    max_pages: u32,
    font_scale: f64,
    hyph: Option<Arc<Hyph>>,
    paragraphs: Cell<u64>,
    tables: Cell<u64>,
}

impl<'f> WordLayout<'f> {
    #[must_use]
    pub fn new(fonts: &'f FontDb, view: WordView, max_pages: u32, hyph: Option<Arc<Hyph>>) -> Self {
        // Read mode enlarges text for reading on screens
        let font_scale = if view.mode == WordMode::Read { 1.15 } else { 1.0 };
        Self { fonts, view, max_pages, font_scale, hyph, paragraphs: Cell::new(0), tables: Cell::new(0) }
    }

    /// Font of a run; superscript and subscript are smaller.
    fn font_of(&self, style: &RunStyle) -> FontSpec {
        let size = if style.vert.is_some() { style.size * 0.65 } else { style.size };
        FontSpec { family: style.font.clone(), size: size * self.font_scale, bold: style.bold, italic: style.italic }
    }

    /// Advance of text in a run: the font's width, scaled and with the run's spacing after each character.
    fn width(&self, text: &str, font: &FontSpec, style: &RunStyle) -> f64 {
        let w = self.fonts.measure(text, font);
        // The common case has neither: no extra work
        if style.scale.is_none() && style.spacing.is_none() {
            return w;
        }
        w * style.scale.unwrap_or(1.0) + style.spacing.unwrap_or(0.0) * js::utf16_len(text) as f64
    }

    /// Character boundaries of text in a run, one per UTF-16 unit and one more.
    fn edges_of(&self, text: &str, font: &FontSpec, style: &RunStyle) -> Vec<f64> {
        let edges = self.fonts.edges(text, font);
        if style.scale.is_none() && style.spacing.is_none() {
            return edges;
        }
        // Scaled, plus the spacing after each earlier character
        let (scale, spacing) = (style.scale.unwrap_or(1.0), style.spacing.unwrap_or(0.0));
        edges.into_iter().enumerate().map(|(i, v)| v * scale + spacing * i as f64).collect()
    }

    /// Paragraphs become line units, tables row units; tables nested deeper than 6 levels are dropped.
    fn block_units<'m>(&self, blocks: &'m [Block], width: f64, depth: u32, pitch: f64) -> Units<'m> {
        let mut out = Vec::new();
        // In document order
        for block in blocks {
            match block {
                Block::Para(p) => out.extend(self.para_units(p, width, None, pitch)),
                Block::Table(t) if depth < 6 => out.extend(self.table_units(t, width, depth, pitch)),
                // Hostile nesting ends here
                Block::Table(_) => {}
            }
        }
        out
    }
}

/// Superscript and subscript move the baseline by a share of the size.
fn baseline_shift(style: &RunStyle, font_scale: f64) -> f64 {
    let vert = match style.vert {
        Some(VertAlign::Sup) => -style.size * 0.35 * font_scale,
        Some(VertAlign::Sub) => style.size * 0.15 * font_scale,
        None => 0.0,
    };
    // A raised or lowered run adds its own shift
    vert - style.raise.unwrap_or(0.0) * font_scale
}

/// Lays out the whole document.
#[must_use]
pub fn layout(model: &WordModel, fonts: &FontDb, view: WordView, max_pages: u32) -> LayoutResult {
    let hyph = model.hyphenation.map(|settings| Arc::new(Hyph { settings, hyphenator: Hyphenator::default() }));
    let lay = WordLayout::new(fonts, view, max_pages, hyph);
    let first = paginate::paginate(&lay, model, 0);
    // NUMPAGES in the body is drawn before the count is known: lay out once more with it. The field was measured as
    // two digits both times, so lines and pages come out the same
    if model.body_page_count {
        let pages = u32::try_from(first.pages.len()).unwrap_or(u32::MAX);
        return paginate::paginate(&lay, model, pages);
    }
    first
}

impl<'f> WordLayout<'f> {
    /// Draws what a placed unit holds at its top-left corner.
    fn draw_unit(&self, sink: &mut Sink, unit: &Unit, x: f64, y: f64) {
        // The unit knows what it is
        match &unit.draw {
            Draw::Nothing => {}
            Draw::Separator => {
                sink.items.push(draw::rule_item((x, y + 9.0), (x + 144.0, y + 9.0), "#000000", 0.5, false));
            }
            // Lines and rows draw at the place the paginator chose
            Draw::Line(line) => self.draw_line(sink, line, x, y),
            Draw::Row(row) => self.draw_row(sink, row, unit.h, x, y),
        }
    }
}
