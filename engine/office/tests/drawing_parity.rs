//! The drawing core, charts and number formats against what v1.0 answered for random inputs
//! (`data/generate-drawing.ts`). `VD_DRAWING_CASES` points at a larger recorded set.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "common/compare.rs"]
mod compare;
#[path = "../../base/tests/common/scenes.rs"]
mod scenes;

use std::sync::Arc;

use serde_json::Value;
use vd_contracts::{LinkRegion, OpenLimits, TextRun};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::package::xml::{XNode, XmlLimits, kid, kids, parse_xml, path};
use vd_engine_base::scene::{Gradient, GradientStop, ItemKind, RectItem, SceneItem};
use vd_engine_office::chart::chart_drawing;
use vd_engine_office::drawing::{
    Fill, FillCrop, GroupMap, HostText, LineSpec, ShapeBox, Theme, color_of, draw_diagram, draw_shape_tree, fill_of,
    line_of, polygon_names,
};
use vd_engine_office::sheet::numfmt::{NumFormat, Value as Cell};
use vd_formats::{LimitsProfile, limits_for};

use compare::{differs, each, parsed};

const PART: &str = "ppt/slides/slide1.xml";

/// The package is written as hex: two digits a byte.
fn unhex(text: &str) -> Vec<u8> {
    // Pairs of digits, in order
    let pairs = text.as_bytes().chunks(2);
    pairs.map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap()).collect()
}

fn xml(source: &Value) -> XNode {
    parse_xml(source.as_str().unwrap(), XmlLimits::default()).unwrap()
}

struct Shared {
    fonts: FontDb,
    zip: Vec<u8>,
    pictures: Vec<Arc<[u8]>>,
}

fn desktop() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

fn package(shared: &Shared) -> OpcPackage {
    OpcPackage::open(shared.zip.clone(), desktop()).unwrap()
}

/// One shape tree, drawn the way Word or SmartArt draws it.
fn tree(case: &Value, shared: &Shared) -> Vec<String> {
    let theme = Theme::parse(Some(&xml(&case["theme"])), None);
    let shapes = xml(&case["xml"]);
    // Each case gets a fresh package, so nothing is cached between them
    let mut pkg = package(shared);
    let drawn = match case.get("root") {
        // The host draws a box in a colour that tells the flip
        Some(root) => {
            let n = |k: &str| root[k].as_f64().unwrap();
            let map = GroupMap { ox: n("ox"), oy: n("oy"), sx: n("sx"), sy: n("sy") };
            let mut host = |_: &XNode, at: ShapeBox| {
                let fill = if at.flip_h { "#ff0000" } else { "#0000ff" };
                let rect = RectItem {
                    x: at.rect.x,
                    y: at.rect.y,
                    w: at.rect.w,
                    h: at.rect.h,
                    fill: Some(vd_engine_base::scene::Paint::Color(fill.to_owned())),
                    ..RectItem::default()
                };
                Some(HostText { items: vec![SceneItem::from(ItemKind::Rect(rect))], ..HostText::default() })
            };
            draw_shape_tree(&mut pkg, PART, &shapes, map, &theme, &shared.fonts, &mut host)
        }
        None => draw_diagram(&mut pkg, PART, &shapes, &theme, &shared.fonts),
    };
    // Both fail, or both draw
    let want = &case["out"];
    let drawn = match (drawn, want.get("error")) {
        (Ok(drawn), None) => drawn,
        (Err(_), Some(_)) => return Vec::new(),
        (got, _) => return vec![format!("tree error: v1.0 {:?}, port {:?}", want.get("error"), got.err())],
    };
    // Items are read back as scene items
    let whole = serde_json::json!({ "width": 0, "height": 0, "items": want["items"] });
    // The recorder writes a picture's length in place of its bytes
    let picture = |v: &Value| {
        let found = shared.pictures.iter().find(|p| v["bytes"] == format!("bytes:{}", p.len()));
        found.unwrap().clone()
    };
    let expected = scenes::scene(&whole, &picture);
    // Items, then the text layer; links only come back the Word way
    let mut out = Vec::new();
    out.extend(each("items", &expected.items, &drawn.items));
    let runs: Vec<TextRun> = parsed(&want["runs"]);
    out.extend(each("runs", &runs, &drawn.runs));
    let links: Vec<LinkRegion> = want.get("links").map(parsed).unwrap_or_default();
    if case.get("root").is_some() {
        out.extend(each("links", &links, &drawn.links));
    }
    out
}

/// The first place two JSON values differ: numbers within 1e-6, a missing member the same as null.
fn unlike(at: &str, want: &Value, got: &Value) -> Option<String> {
    let none = Value::Null;
    match (want, got) {
        // v1.0 leaves an unset dash out
        (Value::Null, Value::Bool(false)) => None,
        // and an unset anchor, which means the start
        (Value::Null, Value::String(s)) if s == "start" && at.ends_with(".anchor") => None,
        (Value::Number(a), Value::Number(b)) => {
            let close = (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() <= 1e-6;
            (!close).then(|| format!("{at}: v1.0 {a}, port {b}"))
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            a.iter().zip(b).enumerate().find_map(|(i, (a, b))| unlike(&format!("{at}[{i}]"), a, b))
        }
        // Every member of either side
        (Value::Object(a), Value::Object(b)) => a
            .keys()
            .chain(b.keys())
            .find_map(|k| unlike(&format!("{at}.{k}"), a.get(k).unwrap_or(&none), b.get(k).unwrap_or(&none))),
        _ => (want != got).then(|| format!("{at}: v1.0 {want:.200}, port {got:.200}")),
    }
}

/// Whether the first chart group of the plot area is a pie or doughnut with no series.
fn pie_without_series(space: &XNode) -> bool {
    let groups = path(Some(space), &["chart", "plotArea"]);
    let first = kids(groups, None).into_iter().find(|n| n.name.ends_with("Chart"));
    first.is_some_and(|n| ["pieChart", "doughnutChart"].contains(&n.name.as_str()) && kid(Some(n), "ser").is_none())
}

fn chart(case: &Value) -> Vec<String> {
    let want = &case["out"];
    let got = chart_drawing(&xml(&case["xml"]), case["w"].as_f64().unwrap(), case["h"].as_f64().unwrap());
    if want.get("error").is_some() {
        // Kept difference: v1.0 throws on a pie group without series beside a group that has some
        let empty_pie = pie_without_series(&xml(&case["xml"]));
        return if empty_pie { Vec::new() } else { vec!["chart: v1.0 failed".to_owned()] };
    }
    // Compared as JSON: a degenerate axis gives non-numbers in both, which JSON writes as null
    let actual = serde_json::to_value(&got.drawing).unwrap();
    let mut out = Vec::new();
    out.extend(unlike("drawing", &want["drawing"], &actual));
    let title = want.get("title").and_then(Value::as_str).map(str::to_owned);
    out.extend(differs("chart title", &title, &got.title));
    out
}

fn formats(cases: &Value) -> Vec<String> {
    let mut out = Vec::new();
    // Every value of the batch is reported, not only the first
    for case in cases.as_array().unwrap() {
        let code = case["code"].as_str().unwrap();
        let value = match &case["value"] {
            Value::String(text) => Cell::Text(text),
            Value::Bool(b) => Cell::Bool(*b),
            // The text form keeps every bit of the number
            _ => Cell::Number(case["exact"].as_str().unwrap().parse().unwrap()),
        };
        // Text and colour must match exactly
        let got = NumFormat::parse(code).format(value, case["date1904"].as_bool().unwrap());
        let want = &case["out"];
        let expected = (want["text"].as_str().unwrap(), want.get("color").and_then(Value::as_str));
        if expected != (got.text.as_str(), got.color) {
            out.push(format!("format {code:?} of {}: v1.0 {expected:?}, port {got:?}", case["value"]));
        }
    }
    out
}

fn expected_fill(v: &Value) -> Option<Fill> {
    // The JSON of v1.0 names the kind of fill
    let text = |k: &str| v[k].as_str().unwrap().to_owned();
    // A missing kind is no fill at all
    Some(match v.get("kind")?.as_str().unwrap() {
        "solid" => Fill::Solid(text("color")),
        "none" => Fill::None,
        "picture" => Fill::Picture {
            rid: text("rid"),
            crop: v.get("crop").map(|c| {
                let n = |k: &str| c[k].as_f64().unwrap();
                FillCrop { l: n("l"), t: n("t"), r: n("r"), b: n("b") }
            }),
        },
        _ => {
            // Anything else is a gradient
            let g = &v["gradient"];
            let stops = g["stops"].as_array().unwrap().iter();
            let stops = stops
                .map(|s| GradientStop { pos: s["pos"].as_f64().unwrap(), color: s["color"].as_str().unwrap().into() })
                .collect();
            Fill::Gradient(Gradient { angle: g["angle"].as_f64().unwrap(), stops })
        }
    })
}

fn expected_line(v: &Value) -> Option<LineSpec> {
    // Optional members stay absent
    let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    // No width means there was no line
    Some(LineSpec {
        width: v.get("width")?.as_f64().unwrap(),
        color: text("color"),
        dash: v["dash"].as_bool().unwrap(),
        none: v["none"].as_bool().unwrap(),
        head: text("head"),
        tail: text("tail"),
    })
}

fn paint(case: &Value) -> Vec<String> {
    // Some cases remap two logical colour names
    let map = case["mapped"].as_bool().unwrap().then(|| xml(&Value::from(r#"<clrMap bg1="dk1" tx1="accent2"/>"#)));
    let theme = Theme::parse(Some(&xml(&case["theme"])), map.as_ref());
    let node = xml(&case["xml"]);
    let ph = case.get("ph").and_then(Value::as_str);
    // Fill, line and one colour of the same theme
    let mut out = Vec::new();
    out.extend(differs("fill", &expected_fill(&case["fill"]), &fill_of(Some(&node), &theme, ph)));
    out.extend(differs("line", &expected_line(&case["line"]), &line_of(Some(&node), &theme, ph)));
    let color = case["color"].as_str().map(str::to_owned);
    out.extend(differs("colour", &color, &color_of(Some(&xml(&case["holder"])), &theme, ph)));
    out
}

#[test]
fn drawing_parity_with_v1_on_random_inputs() {
    let file = std::env::var("VD_DRAWING_CASES")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/drawing.jsonl").to_owned());
    // The first line is the shared package
    let text = std::fs::read_to_string(file).unwrap();
    let mut lines = text.lines();
    let head: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    // Every polygon preset of v1.0 is there
    assert_eq!(polygon_names().count() as u64, head["presets"].as_u64().unwrap());
    // Pictures are recorded by length, so their bytes are read from here
    let zip = unhex(head["package"].as_str().unwrap());
    let mut pkg = OpcPackage::open(zip.clone(), desktop()).unwrap();
    let names = ["ppt/media/a.png", "ppt/media/b.svg", "ppt/media/c.emf"];
    let pictures = names.iter().map(|n| pkg.bytes(n).unwrap().unwrap()).collect();
    let shared = Shared { fonts: scenes::fonts(), zip, pictures };
    let (mut count, mut failed) = (0, Vec::new());
    // One case a line
    for line in lines {
        let case: Value = serde_json::from_str(line).unwrap();
        let problems = if let Some(c) = case.get("tree") {
            tree(c, &shared)
        } else if let Some(c) = case.get("chart") {
            chart(c)
        } else if let Some(c) = case.get("formats") {
            formats(c)
        } else {
            paint(&case["paint"])
        };
        count += 1;
        if !problems.is_empty() {
            failed.push(format!("case {}: {}", case["i"], problems.join("\n  ")));
        }
    }
    println!("{count} cases compared");
    // Only the first differences are printed
    let shown = failed.iter().take(12).cloned().collect::<Vec<_>>().join("\n");
    assert!(failed.is_empty(), "{} of {count} cases differ\n{shown}", failed.len());
}
