//! Vector text (F-VEC-16, 17): point and area text laid out from the font pack and drawn as outlines, alignment, tracking,
//! styles, wrapping, what is not drawn (text on a path), and the runs, hit testing, selection, find and copy built from
//! the same layout.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use serde_json::{Value, json};
use vd_contracts::{Bitmap, FindHit, PointPt, Pos, VectorHandle, WarningCode};

/// The box of non-white pixels and their count.
struct Ink {
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
    n: u32,
}

fn ink(b: &Bitmap) -> Option<Ink> {
    let mut found = Ink { x0: u32::MAX, x1: 0, y0: u32::MAX, y1: 0, n: 0 };
    // Every pixel darker than 200 in some channel
    for y in 0..b.height {
        for x in (0..b.width).filter(|&x| at(b, x, y).iter().any(|v| *v < 200)) {
            found.n += 1;
            (found.x0, found.x1) = (found.x0.min(x), found.x1.max(x));
            (found.y0, found.y1) = (found.y0.min(y), found.y1.max(y));
        }
    }
    // Blank pictures have no box
    (found.n > 0).then_some(found)
}

fn page(h: &dyn VectorHandle) -> Bitmap {
    render(h, 0, 1.0)
}

/// The ink of one text node.
fn inked(node: Value) -> Ink {
    ink(&page(open(&[node]).as_ref())).unwrap()
}

/// Black text with changes to its style.
fn styled(x: f64, y: f64, s: &str, size: f64, style: Value) -> Value {
    styled_text(x, y, s, size, rgb(0, 0, 0), style)
}

// Ported: packages/engine-ts/test/vector-text.test.ts "F-VEC-16 text drawing > [F-VEC-16] draws point text as glyph outlines on its baseline in the run's colour"
#[test]
fn f_vec_16_draws_point_text_on_its_baseline_in_the_run_colour() {
    // 40-point text with its baseline at y = 100 sits above it and starts at x = 20
    let i = inked(text(20.0, 100.0, "Hello", 40.0));
    assert!(i.n > 300, "{}", i.n);
    assert!((18..=26).contains(&i.x0), "{}", i.x0);
    assert!(i.y1 <= 104 && i.y0 > 55, "{} {}", i.y0, i.y1);
    // The run's fill colour is used
    let red = page(open(&[styled_text(20.0, 100.0, "Hello", 40.0, rgb(255, 0, 0), json!({}))]).as_ref());
    assert!(at(&red, i.x0 + 4, (i.y0 + i.y1) / 2)[0] > 0);
}

/// Point text at (100, 100) with a paragraph alignment.
fn justified(justify: &str) -> Value {
    let mut node = text(100.0, 100.0, "Align", 30.0);
    node["kind"]["para"] = json!({ "justify": justify });
    node
}

fn width(style: Value) -> u32 {
    let i = inked(styled(10.0, 100.0, "Width", 30.0, style));
    i.x1 - i.x0
}

// Ported: packages/engine-ts/test/vector-text.test.ts "F-VEC-16 text drawing > [F-VEC-16] aligns text about its origin (left, center, right) and applies tracking, bold and all caps"
#[test]
fn f_vec_16_aligns_about_the_origin_and_applies_the_styles() {
    // Centre is symmetric about x = 100, right ends at it, left starts at it
    let (c, r, l) = (inked(justified("Center")), inked(justified("Right")), inked(justified("Left")));
    assert!((i64::from(c.x0 + c.x1) / 2 - 100).abs() < 6);
    assert!(r.x1.abs_diff(100) < 6);
    assert!(l.x0.abs_diff(100) < 6);
    // Tracking, bold and horizontal scale widen; all caps changes the shapes
    assert!(width(json!({ "tracking": 300 })) > width(json!({})) + 20);
    assert!(width(json!({ "font_style": "Bold" })) > width(json!({})));
    assert!(f64::from(width(json!({ "h_scale": 200 }))) > f64::from(width(json!({}))) * 1.6);
    let lower = inked(text(10.0, 100.0, "nnnn", 30.0));
    let upper = inked(styled(10.0, 100.0, "nnnn", 30.0, json!({ "all_caps": true })));
    assert!(upper.y0 < lower.y0);
}

/// Area text in a frame 100 points wide.
fn area_text(s: &str) -> Value {
    let frame = poly(&[(20.0, 20.0), (120.0, 20.0), (120.0, 180.0), (20.0, 180.0)], true);
    // Only what area layout reads
    let style = json!({
        "font_family": "Liberation Sans", "font_style": "Regular", "size": 20, "tracking": 0,
        "fill": solid(rgb(0, 0, 0)), "stroke": none(),
    });
    let kind = json!({
        "type": "text", "kind": { "kind": "area", "frame": frame }, "xf": [1, 0, 0, 1, 0, 0],
        "runs": [{ "text": s, "style": style }], "para": { "justify": "Left" },
    });
    // Placed by its frame alone
    node(kind, &[])
}

// Ported: packages/engine-ts/test/vector-text.test.ts "F-VEC-16 text drawing > [F-VEC-16] breaks lines at newlines and wraps area text at the frame's width"
#[test]
fn f_vec_16_breaks_at_newlines_and_wraps_area_text() {
    // Two paragraphs make two baselines one leading apart
    let two = open(&[text(20.0, 60.0, "one\ntwo", 20.0)]);
    let runs = two.text_runs(0);
    assert_eq!(lines(two.as_ref()), ["one", "two"]);
    assert!((runs[1].rect.y - runs[0].rect.y - 24.0).abs() < 0.5);
    // A long sentence in a 100-point frame wraps into several lines
    let sentence = "The quick brown fox jumps over the lazy dog";
    let h = open(&[area_text(sentence)]);
    let wrapped = h.text_runs(0);
    assert!(wrapped.len() >= 3);
    assert!(wrapped.iter().all(|r| r.rect.w <= 101.0 && r.rect.x >= 19.0));
    assert_eq!(lines(h.as_ref()).join(" ").split_whitespace().collect::<Vec<_>>().join(" "), sentence);
    assert!(ink(&page(h.as_ref())).unwrap().x1 <= 122);
}

// Ported: packages/engine-ts/test/vector-text.test.ts "F-VEC-16 text drawing > [F-VEC-16] draws underline and strike-through, and reports text on a path as not drawn"
#[test]
fn f_vec_16_draws_underline_and_reports_text_on_a_path() {
    // An underline adds ink
    let plain = inked(text(20.0, 100.0, "Under", 30.0));
    let under = inked(styled(20.0, 100.0, "Under", 30.0, json!({ "underline": true })));
    assert!(under.n > plain.n);
    let struck = inked(styled(20.0, 100.0, "Under", 30.0, json!({ "strikethrough": true })));
    assert!(struck.n > plain.n);
    // Text on a path draws nothing and is reported
    let line = poly(&[(0.0, 0.0), (100.0, 100.0)], false);
    let style = json!({ "font_family": "Liberation Sans", "size": 20, "fill": solid(rgb(0, 0, 0)) });
    let kind = json!({
        "type": "text", "kind": { "kind": "onpath", "path": line, "start": 0 }, "xf": [1, 0, 0, 1, 0, 0],
        "runs": [{ "text": "Curved", "style": style }], "para": {},
    });
    let h = open(&[node(kind, &[])]);
    assert!(ink(&page(h.as_ref())).is_none());
    assert!(warned(h.as_ref(), WarningCode::FeatureNotSupported));
}

// Ported: packages/engine-ts/test/vector-text.test.ts "F-VEC-17 text runs, find and selection > [F-VEC-17] reports one run per line with its page rectangle and per-character edges, relative to the artboard"
#[test]
fn f_vec_17_reports_one_run_per_line_relative_to_the_artboard() {
    let boards = json!([artboard(0.0, 0.0, 200.0, 200.0, "A"), artboard(400.0, 0.0, 600.0, 200.0, "B")]);
    let h = vector(&of(&[text(430.0, 60.0, "Second board", 20.0)], json!({ "artboards": boards })));
    // On the second artboard x is relative to it
    assert!(h.text_runs(0).is_empty());
    // One edge per boundary, ascending
    let run = h.text_runs(1).remove(0);
    assert_eq!(run.text, "Second board");
    assert!((run.rect.x - 30.0).abs() < 1e-3);
    assert_eq!(run.edges_pt.len(), "Second board".len() + 1);
    assert!((run.edges_pt[0] - 30.0).abs() < 1e-3);
    assert!(run.edges_pt.windows(2).all(|w| w[1] >= w[0]));
    assert!((run.rect.w - (run.edges_pt.last().unwrap() - run.edges_pt[0])).abs() < 1e-3);
}

fn pos(offset: u32) -> Pos {
    Pos { page: 0, run: 0, offset }
}

// Ported: packages/engine-ts/test/vector-text.test.ts "F-VEC-17 text runs, find and selection > [F-VEC-17] finds text with the exact rectangle of the match, hit-tests, selects and copies"
#[test]
fn f_vec_17_finds_hit_tests_selects_and_copies() {
    let h = open(&[text(20.0, 100.0, "Hello world", 24.0)]);
    let run = h.text_runs(0).remove(0);
    // The hit starts at the sixth character's edge
    let hits = find(h.as_ref(), "world", false);
    assert_eq!(hits.len(), 1);
    let FindHit::Paged { index, rect, text } = &hits[0] else { panic!("{hits:?}") };
    assert_eq!((*index, text.as_str()), (0, "world"));
    assert!((rect.x - run.edges_pt[6]).abs() < 1e-3);
    assert!(find(h.as_ref(), "WORLD", true).is_empty());
    assert!(find(h.as_ref(), "absent", false).is_empty());
    assert!(find(h.as_ref(), "", false).is_empty());
    // A point inside the run hits it
    let hit = h.hit_test(0, PointPt { x: run.rect.x + 3.0, y: run.rect.y + 5.0 }).unwrap();
    assert_eq!(hit.pos.map(|p| (p.page, p.run)), Some((0, 0)));
    let selected = h.selection_rects(pos(0), pos(5));
    assert_eq!(selected.len(), 1);
    assert!((selected[0].rect.w - (run.edges_pt[5] - run.edges_pt[0])).abs() < 1e-3);
    assert_eq!(h.text(Some((pos(6), pos(11)))), "world");
    assert_eq!(h.text(None), "Hello world");
    // A page that does not exist answers with nothing
    assert!(h.hit_test(1, PointPt { x: 0.0, y: 0.0 }).is_none());
}

// Ported: packages/engine-ts/test/vector-text.test.ts "F-VEC-17 text runs, find and selection > [F-VEC-17] leaves out text in hidden layers, turned text, and template layers"
#[test]
fn f_vec_17_leaves_out_hidden_turned_and_template_text() {
    let mut turned = text(0.0, 0.0, "turned", 20.0);
    turned["kind"]["xf"] = json!([0, 1, -1, 0, 100, 100]);
    let hidden = with(text(10.0, 80.0, "hidden", 20.0), json!({ "visible": false }));
    let shown = layer(&[text(10.0, 50.0, "shown", 20.0), hidden, turned]);
    // A template layer is not searched
    let template = layer_kind(&[text(10.0, 120.0, "template", 20.0)], json!({ "template": true }));
    // Only visible, upright text in drawn layers can be searched
    let h = vector(&bytes(&doc(&[shown, template], json!({}))));
    assert_eq!(lines(h.as_ref()), ["shown"]);
    assert_eq!(h.text(None), "shown");
}

#[test]
fn f_vec_16_aligns_point_and_area_text_and_adds_tracking() {
    let run = |kind: Value, justify: &str, tracking: i32| {
        let mut n = styled_text(100.0, 100.0, "abcd", 10.0, rgb(0, 0, 0), json!({ "tracking": tracking }));
        n["kind"]["para"]["justify"] = json!(justify);
        // Area text is placed by its frame, not by the matrix
        if !kind.is_null() {
            n["kind"]["kind"] = kind;
            n["kind"]["xf"] = json!([1, 0, 0, 1, 0, 0]);
        }
        open(&[n]).text_runs(0)[0].rect
    };
    let left = run(Value::Null, "Left", 0);
    assert!((left.x - 100.0).abs() < 1e-9);
    assert!((run(Value::Null, "Center", 0).x - (100.0 - left.w / 2.0)).abs() < 1e-9);
    assert!((run(Value::Null, "Right", 0).x - (100.0 - left.w)).abs() < 1e-9);
    // A frame from 20 to 180
    let area = || json!({ "kind": "area", "frame": rect(20.0, 20.0, 180.0, 180.0) });
    assert!((run(area(), "Left", 0).x - 20.0).abs() < 1e-9);
    assert!((run(area(), "Center", 0).x - (100.0 - left.w / 2.0)).abs() < 1e-9);
    assert!((run(area(), "Right", 0).x - (180.0 - left.w)).abs() < 1e-9);
    // A thousandth of the size per unit and character: four times ten points
    assert!((run(Value::Null, "Left", 1000).w - left.w - 40.0).abs() < 1e-9);
}

#[test]
fn f_vec_16_lays_out_100_000_characters_and_no_more() {
    let long = "a".repeat(100_001);
    let h = open(&[text(0.0, 100.0, &long, 10.0)]);
    assert_eq!(h.text_runs(0)[0].text.len(), 100_000);
}

// Written for P3-05: a position past the last artboard, at either end, must not make the walk visit pages one by one
#[test]
fn f_vec_17_bounds_a_selection_that_starts_or_ends_past_the_last_artboard() {
    let h = open(&[text(10.0, 50.0, "Hello", 20.0)]);
    let (start, far) = (Pos { page: 0, run: 0, offset: 1 }, Pos { page: u32::MAX, run: 0, offset: 0 });
    let started = std::time::Instant::now();
    // The order of the two ends does not matter; everything up to the end of the document is selected
    for (from, to) in [(start, far), (far, start)] {
        assert_eq!(h.text(Some((from, to))), "ello");
        assert_eq!(h.selection_rects(from, to).len(), 1);
    }
    // Both past the end select nothing
    assert_eq!(h.text(Some((far, far))), "");
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
}
