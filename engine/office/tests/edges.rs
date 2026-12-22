//! Layout features from hand-built models, and the edges hostile models reach.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "data/spec.rs"]
#[allow(dead_code)]
mod spec;

use std::sync::{Arc, OnceLock};

use vd_contracts::{PaperTheme, WordMode, WordView};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::scene::ItemKind;
use vd_engine_office::word::layout::{LayoutResult, layout};
use vd_engine_office::word::model::*;

fn fonts() -> &'static FontDb {
    static FONTS: OnceLock<FontDb> = OnceLock::new();
    FONTS.get_or_init(spec::scenes::fonts)
}

fn lay(model: &WordModel, mode: WordMode) -> LayoutResult {
    let paper = PaperTheme::Light;
    let view = WordView { mode, markup: false, field_codes: false, paper, web_width_pt: None };
    layout(model, fonts(), view, 100)
}

fn words(text: &str) -> Block {
    let style = Arc::new(RunStyle::default());
    para(vec![Inline::Text { text: text.to_owned(), style, link: None }], ParaProps::default())
}

fn cell(blocks: Vec<Block>) -> TableCell {
    TableCell { span: 1, blocks, borders: true, ..TableCell::default() }
}

fn table(rows: Vec<TableRow>) -> Block {
    Block::Table(Table { grid: vec![200.0], rows, borders: true, ..Table::default() })
}

/// The words on a page, in the order drawn.
fn on_page(result: &LayoutResult, page: usize) -> Vec<String> {
    // Only text items
    let items = &result.pages[page].scene.items;
    items
        .iter()
        // In paint order
        .filter_map(|i| match &i.kind {
            ItemKind::Text(t) => Some(t.text.clone()),
            _ => None,
        })
        .collect()
}

fn model(blocks: Vec<Block>) -> WordModel {
    WordModel { blocks, ..WordModel::default() }
}

#[test]
fn layout_table_over_a_page_break_repeats_its_header() {
    // A header row and far more rows than a page holds
    let row = |text: String, header| TableRow { cells: vec![cell(vec![words(&text)])], header, ..TableRow::default() };
    let mut rows = vec![row("Head".into(), true)];
    rows.extend((0..80).map(|i| row(format!("row{i}"), false)));
    let result = lay(&model(vec![table(rows)]), WordMode::Print);
    assert!(result.pages.len() > 1);
    let second = on_page(&result, 1);
    assert_eq!(second[0], "Head");
    // No row is lost or doubled at the break
    let all: Vec<String> = (0..result.pages.len()).flat_map(|p| on_page(&result, p)).filter(|t| t != "Head").collect();
    assert_eq!(all, (0..80).map(|i| format!("row{i}")).collect::<Vec<_>>());
}

#[test]
fn layout_two_columns_fill_left_then_right() {
    let mut m = model((0..60).map(|i| words(&format!("line{i}"))).collect());
    m.final_section.columns = Columns { count: 2, space: 36.0 };
    // Enough lines to need the second column
    let result = lay(&m, WordMode::Print);
    assert_eq!(result.pages.len(), 1);
    let runs = &result.pages[0].runs;
    let (left, right): (Vec<_>, Vec<_>) = runs.iter().partition(|r| r.rect.x < 200.0);
    assert!(!left.is_empty() && !right.is_empty());
    // The right column starts at the top, at the content's middle plus half the gap
    assert_eq!(right[0].rect.y, left[0].rect.y);
    assert_eq!(right[0].rect.x, 72.0 + (468.0 - 36.0) / 2.0 + 36.0);
}

#[test]
fn layout_footnote_sits_at_the_foot_of_its_page() {
    // A reference in the first paragraph, its note at the foot
    let style = Arc::new(RunStyle { vert: Some(VertAlign::Sup), ..RunStyle::default() });
    let note = Inline::NoteRef { num: 1, kind: NoteKind::Foot, style };
    let mut m = model(vec![para(vec![note], ParaProps::default()), words("body")]);
    m.footnotes.insert(1, vec![words("the note")].into());
    let result = lay(&m, WordMode::Print);
    let runs = &result.pages[0].runs;
    let note = runs.iter().find(|r| r.text == "the note").unwrap();
    // Ends on the bottom margin, under the body and a short rule
    assert!((note.rect.y + note.rect.h - (792.0 - 72.0)).abs() < 2.0, "{:?}", note.rect);
    assert!(result.pages[0].scene.items.iter().any(|i| matches!(&i.kind, ItemKind::Line(l) if l.x2 - l.x1 == 72.0)));
}

#[test]
fn layout_web_view_is_one_page_across_sections() {
    // v1.0 gives each paragraph of an earlier section a page of its own here; one section is one section in every view
    let mut m = model(vec![words("one"), words("two"), words("three")]);
    // A section break after the second paragraph
    let end = SectionProps { continuous: true, ..SectionProps::default() };
    let Block::Para(p) = &mut m.blocks[1] else { panic!() };
    p.section_end = Some(Box::new(end));
    m.final_section.continuous = true;
    let result = lay(&m, WordMode::Web);
    assert_eq!(result.pages.len(), 1);
    assert_eq!(on_page(&result, 0), ["one", "two", "three"]);
}

#[test]
fn layout_edge_page_of_no_size_still_ends() {
    let mut m = model(vec![words("some words that cannot fit anywhere at all")]);
    m.final_section = SectionProps { w: 0.0, h: 0.0, ..SectionProps::default() };
    // Every unit is taller than the page: each still gets placed
    let result = lay(&m, WordMode::Print);
    assert!(!result.pages.is_empty() && result.pages.len() <= 100);
}

#[test]
fn layout_edge_table_nested_past_the_limit_is_cut() {
    // Built from the inside out
    let mut inner = words("deepest");
    // Seven tables deep: the reader may nest more, the layout stops at six
    for level in 0..7 {
        let text = words(&format!("level{level}"));
        inner = table(vec![TableRow { cells: vec![cell(vec![text, inner])], ..TableRow::default() }]);
    }
    let result = lay(&model(vec![inner]), WordMode::Print);
    let seen = on_page(&result, 0);
    assert!(seen.iter().any(|t| t.starts_with("level")));
    assert!(!seen.iter().any(|t| t.contains("deepest")), "{seen:?}");
}

#[test]
fn layout_edge_hostile_numbers_end() {
    // Not-a-number and huge values from a damaged file: the layout still ends
    for bad in [f64::NAN, f64::INFINITY, -1e300, 1e300] {
        // Bad page width, indent, spacing and row height
        let mut m = model(vec![
            words("a b c"),
            table(vec![TableRow { cells: vec![cell(vec![words("d")])], height: Some(bad), ..TableRow::default() }]),
        ]);
        m.final_section.w = bad;
        let Block::Para(p) = &mut m.blocks[0] else { panic!() };
        (p.props.left, p.props.before) = (bad, bad);
        assert!(lay(&m, WordMode::Print).pages.len() <= 100, "{bad}");
    }
}
