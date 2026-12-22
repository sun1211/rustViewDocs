//! Ported from `$SRC` packages/core/test/features/misc-features.test.ts (cases 1 and 3), and the offsets.

use vd_contracts::{FindOptions, OutlineKind, OutlineTarget, PageRect, PointPt, Pos, RectPt, TextRun};
use vd_doc_rules::find::{find_in_text, normalize_query};
use vd_doc_rules::outline::{FlatHeading, build_outline_tree, flatten_outline};
use vd_doc_rules::selection::{order_positions, position_at, selection_rects, selection_text};

/// Two lines of text; characters are 10 pt wide.
fn runs(_page: u32) -> Vec<TextRun> {
    // Two runs, one under the other
    // Character boundaries every 10 pt
    let line = |y: f64, text: &str| TextRun {
        rect: RectPt { x: 0.0, y, w: 50.0, h: 10.0 },
        text: text.into(),
        edges_pt: (0..=5).map(|i| f64::from(i) * 10.0).collect(),
        turn: None,
    };
    vec![line(0.0, "hello"), line(12.0, "world")]
}

fn pos(run: u32, offset: u32) -> Pos {
    Pos { page: 0, run, offset }
}

#[test]
fn nests_headings_tolerating_skipped_levels() {
    // [F-WORD-20] a level 3 heading under a level 1 heading is its child
    let heading = |title: &str, level, index| FlatHeading {
        title: title.into(),
        level,
        target: OutlineTarget { kind: OutlineKind::Page, index },
    };
    // B skips level 2
    let tree = build_outline_tree(&[heading("A", 1, 0), heading("B", 3, 1), heading("C", 1, 2)]);
    assert_eq!(tree.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["A", "C"]);
    assert_eq!(tree[0].children[0].title, "B");
    assert_eq!(flatten_outline(&tree).len(), 3);
}

#[test]
fn selection_positions_rectangles_and_text() {
    // [F-CORE-07] hit test, then a backwards selection put in order
    assert_eq!(position_at(0, &runs(0), PointPt { x: 26.0, y: 15.0 }), Some(pos(1, 3)));
    let (from, to) = order_positions(pos(1, 2), pos(0, 3));
    assert_eq!(from.run, 0);
    let rect = |x, y| PageRect { page: 0, rect: RectPt { x, y, w: 20.0, h: 10.0 } };
    assert_eq!(selection_rects(from, to, &runs), [rect(30.0, 0.0), rect(0.0, 12.0)]);
    assert_eq!(selection_text(from, to, &runs), "lo\nwo");
}

#[test]
fn offsets_count_utf16_units() {
    // The clef before the match is two units, so "cat" starts at 3, not 2
    let options = FindOptions::default();
    assert_eq!(find_in_text("𝄞 cat", "CAT", &options), [3]);
    assert_eq!(find_in_text("𝄞cat", "cat", &FindOptions { whole_word: true, ..options }), [2]);
}

#[test]
fn whole_words_case_and_the_result_cap() {
    // The same values as `$SRC` case F-CORE-08
    assert_eq!(normalize_query("  a   b "), "a b");
    // Whole word skips "concat"; match case skips "Cat"
    let whole = FindOptions { whole_word: true, ..FindOptions::default() };
    assert_eq!(find_in_text("cat concat Cat", "cat", &whole), [0, 11]);
    let cased = FindOptions { match_case: true, ..FindOptions::default() };
    assert_eq!(find_in_text("cat concat Cat", "cat", &cased), [0, 7]);
    let two = FindOptions { max_results: Some(2), ..FindOptions::default() };
    assert_eq!(find_in_text("aaaa", "a", &two), [0, 1]);
    assert!(find_in_text("aaaa", "   ", &two).is_empty());
}
