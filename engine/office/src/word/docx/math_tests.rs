//! Equation reading and box layout (`$SRC` `test/word-math`).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::path::Path;

use vd_contracts::{FontFile, FontStyle};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::package::xml::{XmlLimits, parse_xml};
use vd_engine_base::scene::{ItemKind, TextItem};

use super::math::{Arg, Node, math_text, read_equation};
use super::math_layout::{Box_, layout_equation};
use crate::word::model::RunStyle;

/// One metric-stable font of the pack is enough to measure.
fn fonts() -> FontDb {
    // The manifest the app ships lists every face
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let list: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let entries = list.as_array().or_else(|| list["fonts"].as_array()).unwrap();
    let files: Vec<FontFile> = entries
        .iter()
        .map(|entry| {
            let name = entry["file"].as_str().unwrap().to_owned();
            // Each entry becomes a font file in the database
            let style: FontStyle = serde_json::from_value(entry["style"].clone()).unwrap();
            let bytes = std::fs::read(root.join(&name)).unwrap().into();
            FontFile { id: name, family: entry["family"].as_str().unwrap().to_owned(), style, bytes }
        })
        .collect();
    let mut db = FontDb::new();
    db.add(&files);
    db
}

fn read(inner: &str) -> Arg {
    let xml = format!("<m:oMath xmlns:m=\"m\">{inner}</m:oMath>");
    read_equation(&parse_xml(&xml, XmlLimits { max_depth: 1000, max_nodes: 100_000 }).unwrap())
}

fn mr(t: &str) -> String {
    format!("<m:r><m:t>{t}</m:t></m:r>")
}

fn lay(inner: &str, display: bool) -> Box_ {
    layout_equation(&read(inner), &fonts(), &RunStyle { size: 20.0, ..RunStyle::default() }, display)
}

fn words(laid: &Box_) -> Vec<&TextItem> {
    // Only the text items, in drawing order
    // Only the text items, in drawing order
    let text = laid.items.iter().filter_map(|i| match &i.kind {
        ItemKind::Text(t) => Some(t),
        _ => None,
    });
    text.collect()
}

fn word<'a>(laid: &'a Box_, t: &str) -> &'a TextItem {
    words(laid).into_iter().find(|i| i.text == t).unwrap_or_else(|| panic!("no {t}"))
}

fn paths(laid: &Box_) -> usize {
    laid.items.iter().filter(|i| matches!(&i.kind, ItemKind::Path(p) if p.stroke.is_some())).count()
}

fn frac(num: &str, den: &str) -> String {
    format!("<m:f><m:num>{}</m:num><m:den>{}</m:den></m:f>", mr(num), mr(den))
}

// v1.0: [F-WORD-26]
#[test]
fn word_reads_omml_structures_into_nodes() {
    // An n-ary operator with its limits placed under and over
    let nary = format!(
        "<m:nary><m:naryPr><m:chr m:val=\"∑\"/><m:limLoc m:val=\"undOvr\"/></m:naryPr><m:sub>{}</m:sub><m:sup>{}</m:sup>\
         <m:e>{}</m:e></m:nary>",
        mr("i=1"),
        mr("n"),
        mr("x")
    );
    // The nodes come out in reading order
    let delim =
        format!("<m:d><m:dPr><m:begChr m:val=\"[\"/><m:endChr m:val=\"\"/></m:dPr><m:e>{}</m:e></m:d>", mr("y"));
    let arg = read(&format!("{}{nary}{delim}", frac("a", "b")));
    assert!(matches!(arg[0], Node::Frac { .. }));
    assert!(matches!(&arg[1], Node::Nary { chr, under_over: Some(true), .. } if chr == "∑"));
    // An empty end character means no closing delimiter
    assert!(matches!(&arg[2], Node::Delim { beg, end, .. } if beg == "[" && end.is_empty()));
    assert_eq!(math_text(&arg), "a/b∑i=1nx[y");
}

#[test]
fn word_stops_reading_at_the_depth_limit() {
    let deep = format!("{}{}{}", "<m:rad><m:e>".repeat(200), mr("z"), "</m:e></m:rad>".repeat(200));
    // The innermost run is past the limit and is not read
    assert!(!math_text(&read(&deep)).contains('z'));
}

// v1.0: [F-WORD-26]
#[test]
fn word_sets_fractions_above_and_below_a_rule() {
    let display = lay(&frac("1", "2"), true);
    let (num, den) = (word(&display, "1"), word(&display, "2"));
    assert!(num.y < -5.0 && den.y > 5.0);
    assert!((num.font.size - 20.0).abs() < 1e-9);
    assert!(display.items.iter().any(|i| matches!(&i.kind, ItemKind::Rect(r) if r.w > 0.0 && r.h > 0.0)));
    // Inline fractions shrink one level
    assert!((word(&lay(&frac("1", "2"), false), "1").font.size - 14.0).abs() < 1e-9);
}

// v1.0: [F-WORD-26]
#[test]
fn word_raises_scripts_and_slants_variables() {
    // The base is italic at full size, the exponent upright, smaller and raised
    let squared = lay(&format!("<m:sSup><m:e>{}</m:e><m:sup>{}</m:sup></m:sSup>", mr("x"), mr("2")), false);
    let (base, up) = (word(&squared, "x"), word(&squared, "2"));
    assert!(base.font.italic && (base.font.size - 20.0).abs() < 1e-9);
    assert!(!up.font.italic && (up.font.size - 14.0).abs() < 1e-9);
    assert!(up.y < 0.0 && up.x >= base.x + base.width - 0.01);
    // Function names are upright
    let sine = lay(&format!("<m:func><m:fName>{}</m:fName><m:e>{}</m:e></m:func>", mr("sin"), mr("x")), false);
    assert!(!word(&sine, "sin").font.italic);
}

#[test]
fn word_spaces_binary_operators_but_not_a_unary_minus() {
    // A binary plus gets 4/18 em on its left
    let sum = lay(&mr("a+b"), false);
    let (a, plus) = (word(&sum, "a"), word(&sum, "+"));
    assert!((plus.x - (a.x + a.width) - 4.0 / 18.0 * 20.0).abs() < 1e-5);
    let negative = lay(&mr("-a"), false);
    // A leading minus is the unary sign, set tight
    let minus = words(&negative)[0];
    assert_eq!(minus.text, "−");
    let a = word(&negative, "a");
    assert!((a.x - (minus.x + minus.width)).abs() < 1e-5);
}

// v1.0: [F-WORD-26]
#[test]
fn word_stretches_delimiters_only_around_tall_content() {
    // Parentheses around a fraction are drawn as paths taller than the text
    let tall = lay(&format!("<m:d><m:e>{}</m:e></m:d>", frac("a", "b")), true);
    assert_eq!(paths(&tall), 2);
    assert!(tall.ascent + tall.descent > 30.0);
    let flat = lay(&format!("<m:d><m:e>{}</m:e></m:d>", mr("a")), false);
    assert_eq!(words(&flat).iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["(", "a", ")"]);
}

// v1.0: [F-WORD-26]
#[test]
fn word_draws_radicals_matrices_limits_and_equation_arrays() {
    // A square root is a stroked sign over its body
    let root = lay(
        &format!("<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e>{}</m:e></m:rad>", mr("x")),
        false,
    );
    assert!(matches!(&root.items[0].kind, ItemKind::Path(p) if p.stroke.as_deref() == Some("#000000")));
    let row = |x: &str, y: &str| format!("<m:mr><m:e>{}</m:e><m:e>{}</m:e></m:mr>", mr(x), mr(y));
    let matrix = lay(&format!("<m:m>{}{}</m:m>", row("a", "b"), row("c", "d")), false);
    let cells = words(&matrix);
    assert_eq!(cells.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["a", "b", "c", "d"]);
    assert!((cells[0].y - cells[1].y).abs() < 1e-9 && cells[2].y > cells[0].y && cells[1].x > cells[0].x);
    // Limits under and over a larger sign
    let nary = format!(
        "<m:nary><m:naryPr><m:chr m:val=\"∑\"/></m:naryPr><m:sub>{}</m:sub><m:sup>{}</m:sup><m:e>{}</m:e></m:nary>",
        mr("i"),
        mr("n"),
        mr("x")
    );
    let sum = lay(&nary, true);
    let (op, low, high) = (word(&sum, "∑"), word(&sum, "i"), word(&sum, "n"));
    assert!(op.font.size > 20.0 && high.y < op.y - 20.0 && low.y > op.y);
    // An equation array aligns its rows at &
    let rows = format!("<m:eqArr><m:e>{}</m:e><m:e>{}</m:e></m:eqArr>", mr("x&amp;=1"), mr("yy&amp;=2"));
    let array = lay(&rows, false);
    let equals: Vec<f64> = words(&array).iter().filter(|t| t.text == "=").map(|t| t.x).collect();
    assert!(equals.len() == 2 && (equals[0] - equals[1]).abs() < 1e-5);
}

#[test]
fn word_drops_alignment_marks_from_the_text_and_centres_a_rule_on_the_axis() {
    // `&` only aligns rows; it is not part of what find and copy see
    assert_eq!(math_text(&read(&mr("x&amp;=1"))), "x=1");
    // The fraction rule sits a quarter em above the baseline
    let laid = lay(&frac("1", "2"), true);
    // Its centre line, from the rectangle
    let rule = laid.items.iter().find_map(|i| match &i.kind {
        ItemKind::Rect(r) => Some(r.y + r.h / 2.0),
        _ => None,
    });
    // A quarter of the 20 pt size, upwards
    assert!((rule.unwrap() + 5.0).abs() < 0.6, "{rule:?}");
}
