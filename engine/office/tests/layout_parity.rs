//! Random hand-built Word models laid out here and by `$SRC` (`data/generate-layout.ts`): pages, text layer, links,
//! handle answers and text boxes must agree within 1e-6.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "data/spec.rs"]
mod spec;

use std::path::Path;

use serde_json::Value;
use vd_contracts::{CancelToken, FindOptions, PointPt};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::scene::{ImageCache, Scene};
use vd_engine_office::word::handle::{WordDeps, create_word_handle};
use vd_engine_office::word::layout::{LinkedBox, layout, layout_linked_box, layout_text_box, measure_blocks};
use vd_engine_office::word::model::VectorResult;

use spec::scenes;

/// The numbers and the rest of a printed value.
fn tokens(text: &str) -> (Vec<String>, String) {
    let (mut numbers, mut rest) = (Vec::new(), String::new());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_ascii_digit() {
            rest.push(c);
            continue;
        }
        // A run of digits and points
        let mut number = c.to_string();
        // Digits and the point only: an "e" after digits is part of a colour such as #b5082e, not an exponent
        while let Some(&d) = chars.peek().filter(|d| d.is_ascii_digit() || **d == '.') {
            number.push(d);
            chars.next();
        }
        // The number is replaced by a mark in the rest
        rest.push('#');
        numbers.push(number);
    }
    (numbers, rest)
}

/// Whether two printed values are the same but for the last digits of their numbers.
fn near(a: &str, b: &str) -> bool {
    let ((na, ta), (nb, tb)) = (tokens(a), tokens(b));
    // The same digits, or two numbers within the tolerance ("3.143.14" in a text is no number and must be equal)
    let close = |x: &String, y: &String| {
        x == y || x.parse::<f64>().ok().zip(y.parse::<f64>().ok()).is_some_and(|(x, y)| (x - y).abs() <= 1e-6)
    };
    ta == tb && na.len() == nb.len() && na.iter().zip(&nb).all(|(x, y)| close(x, y))
}

/// The difference of two values, if any.
fn differs<T: std::fmt::Debug>(what: &str, expected: &T, actual: &T) -> Option<String> {
    let (a, b) = (format!("{expected:?}"), format!("{actual:?}"));
    // Shown from just before the first character that differs
    let from = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count().saturating_sub(120);
    let cut = |s: &str| s.chars().skip(from).take(300).collect::<String>();
    (!near(&a, &b)).then(|| format!("{what} (from char {from})\n  expected {}\n  found    {}", cut(&a), cut(&b)))
}

/// The first element of two lists that differs.
fn each<T: std::fmt::Debug>(what: &str, expected: &[T], actual: &[T]) -> Option<String> {
    let found = expected.iter().zip(actual).enumerate().find_map(|(i, (a, b))| differs(&format!("{what}[{i}]"), a, b));
    found.or_else(|| differs(&format!("{what} length"), &expected.len(), &actual.len()))
}

fn parsed<T: serde::de::DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e} in {v}"))
}

fn paged(case: &Value, fonts: &std::sync::Arc<FontDb>) -> Vec<String> {
    // Lay the same model out here
    let (spec, want) = (&case["spec"], &case["paged"]);
    let view = spec::view(&spec["view"]);
    let max_pages = u32::try_from(spec["maxPages"].as_u64().unwrap()).unwrap();
    let got = layout(&spec::model(spec), fonts, view, max_pages);
    let mut out = Vec::new();
    // Each page: size, items, text layer, links
    let pages = want["pages"].as_array().unwrap();
    out.extend(differs("page count", &pages.len(), &got.pages.len()));
    for (i, (page, mine)) in pages.iter().zip(&got.pages).enumerate() {
        let scene: Scene = scenes::scene(&page["scene"], &spec::picture);
        out.extend(differs(
            &format!("page {i} size"),
            &(scene.width, scene.height),
            &(mine.scene.width, mine.scene.height),
        ));
        out.extend(differs(&format!("page {i} background"), &scene.background, &mine.scene.background));
        out.extend(each(&format!("page {i} items"), &scene.items, &mine.scene.items));
        out.extend(each(&format!("page {i} runs"), &parsed::<Vec<_>>(&page["runs"]), &mine.runs));
        out.extend(each(&format!("page {i} links"), &parsed::<Vec<_>>(&page["links"]), &mine.links));
    }
    // Headings and bookmark anchors
    let headings: Vec<(String, u64, u64)> = want["headings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| (h["title"].as_str().unwrap().to_owned(), h["level"].as_u64().unwrap(), h["page"].as_u64().unwrap()))
        .collect();
    let mine: Vec<_> = got.headings.iter().map(|h| (h.title.clone(), u64::from(h.level), u64::from(h.page))).collect();
    out.extend(differs("headings", &headings, &mine));
    let mut anchors: Vec<(String, u64)> = parsed(&want["anchors"]);
    let mut mine: Vec<(String, u64)> = got.anchors.iter().map(|(k, &v)| (k.clone(), u64::from(v))).collect();
    anchors.sort();
    mine.sort();
    out.extend(differs("anchors", &anchors, &mine));
    out.extend(differs("truncated", &want["truncated"].as_bool().unwrap(), &got.truncated));

    // Then the answers a viewer asks for
    // The handle's answers over the same model
    let deps = WordDeps { fonts: fonts.clone(), images: ImageCache::default(), max_pages, encrypted: false };
    let mut handle = create_word_handle(spec::model(spec), deps);
    handle.set_view(view).unwrap();
    out.extend(differs("text", &want["text"].as_str().unwrap().to_owned(), &handle.text(None)));
    // Hit tests at the same points
    for p in want["points"].as_array().unwrap() {
        let page = u32::try_from(p["page"].as_u64().unwrap()).unwrap();
        let point = PointPt { x: p["x"].as_f64().unwrap(), y: p["y"].as_f64().unwrap() };
        out.extend(differs("hit", &parsed::<Option<vd_contracts::Hit>>(&p["hit"]), &handle.hit_test(page, point)));
    }
    // Selection between two positions
    let (from, to) = (parsed(&want["from"]), parsed(&want["to"]));
    out.extend(differs("range", &want["range"].as_str().unwrap().to_owned(), &handle.text(Some((from, to)))));
    let rects: Vec<(u64, [f64; 4])> = want["rects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let side = |k: &str| r["rect"][k].as_f64().unwrap();
            (r["page"].as_u64().unwrap(), [side("x"), side("y"), side("w"), side("h")])
        })
        .collect();
    let mine: Vec<_> = handle
        .selection_rects(from, to)
        .iter()
        .map(|r| (u64::from(r.page), [r.rect.x, r.rect.y, r.rect.w, r.rect.h]))
        .collect();
    out.extend(differs("selection", &rects, &mine));
    // Find with the same options
    let options = FindOptions {
        match_case: want["matchCase"].as_bool().unwrap(),
        whole_word: want["wholeWord"].as_bool().unwrap(),
        max_results: None,
    };
    let hits = handle.find(want["query"].as_str().unwrap(), &options, &CancelToken::default()).unwrap();
    out.extend(differs("find", &parsed::<Vec<_>>(&want["hits"]), &hits));
    out.extend(differs("outline", &parsed::<Vec<_>>(&want["outline"]), &handle.outline()));
    out
}

fn drawn(what: &str, want: &Value, got: &VectorResult) -> Vec<String> {
    // The items alone, read as a scene
    let whole = serde_json::json!({ "width": 0, "height": 0, "items": want["items"] });
    let scene = scenes::scene(&whole, &spec::picture);
    let mut out = Vec::new();
    out.extend(each(&format!("{what} items"), &scene.items, &got.items));
    // Text layer and links of the box
    let runs: Vec<vd_contracts::TextRun> = want.get("runs").map(parsed).unwrap_or_default();
    out.extend(each(&format!("{what} runs"), &runs, &got.runs));
    let links: Vec<vd_contracts::LinkRegion> = want.get("links").map(parsed).unwrap_or_default();
    out.extend(each(&format!("{what} links"), &links, &got.links));
    out
}

fn boxed(case: &Value, fonts: &std::sync::Arc<FontDb>) -> Vec<String> {
    let c = &case["boxed"];
    // A text box, a linked chain and a measurement of the same blocks
    let blocks = spec::model(&c["spec"]).blocks;
    let body = spec::body(&c["body"]);
    let at = spec::draw_at(&c["at"]);
    let side = |v: &Value| (v["w"].as_f64().unwrap(), v["h"].as_f64().unwrap());
    let boxes: Vec<LinkedBox> = c["boxes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| LinkedBox { w: side(b).0, h: side(b).1, body: body.clone() })
        .collect();
    let index = usize::try_from(c["index"].as_u64().unwrap()).unwrap();
    // Lay each out and compare
    let text_box = layout_text_box(&blocks, side(&c["box"]), &body, fonts, at.as_ref());
    let mut out = drawn("text box", &c["textBox"], &text_box);
    out.extend(drawn("linked box", &c["linked"], &layout_linked_box(&blocks, &boxes, index, fonts, at.as_ref())));
    // Frame size
    let measured = measure_blocks(&blocks, c["width"].as_f64().unwrap(), fonts, c["auto"].as_bool().unwrap());
    out.extend(differs("measured", &side(&c["measured"]), &measured));
    out
}

/// The one kept difference: in web and read view v1.0 builds the section again for every block, so each block of a
/// section that ends before the last one opens a page of its own. Here a section is one section in every view.
fn splits_sections_in_v1(spec: &Value) -> bool {
    // A section is long when it ends two or more blocks after it starts
    let mut start = 0;
    let long = spec["blocks"].as_array().unwrap().iter().enumerate().any(|(i, b)| {
        let ends = b.get("sectionEnd").is_some();
        let found = ends && i > start;
        if ends {
            start = i + 1;
        }
        found
    });
    // Print view shares one section object, so only web and read split
    spec["view"]["mode"] != "print" && long
}

#[test]
fn layout_parity_with_v1_on_random_models() {
    // VD_LAYOUT_CASES points at the full recorded set; the committed sample is the default
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/layout.jsonl");
    let path = std::env::var_os("VD_LAYOUT_CASES").map_or(sample, Into::into);
    let fonts = std::sync::Arc::new(scenes::fonts());
    // Read line by line: the full set is large
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let (mut total, mut failed, mut kept, mut shown) = (0, 0, 0, Vec::new());
    // One model per line
    for line in std::io::BufRead::lines(file) {
        let case: Value = serde_json::from_str(&line.unwrap()).unwrap();
        if case.get("paged").is_some() && splits_sections_in_v1(&case["spec"]) {
            kept += 1;
            continue;
        }
        let found = if case.get("paged").is_some() { paged(&case, &fonts) } else { boxed(&case, &fonts) };
        total += 1;
        if !found.is_empty() {
            failed += 1;
            if shown.len() < 8 {
                shown.push(format!("case {}: {}", case["i"], found[0]));
            }
        }
    }
    println!("{total} cases compared, {kept} left out as the kept difference");
    assert!(total >= 100, "only {total} cases");
    assert!(failed == 0, "{failed} of {total} cases differ\n{}", shown.join("\n"));
}
