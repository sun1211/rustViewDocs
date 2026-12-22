//! Scenes as the generator and the v1.0 export write them (JSON of `$SRC` `scene.ts`).
// Test code: a broken fixture should stop the test at once; each test binary uses only some helpers
#![allow(clippy::unwrap_used, clippy::panic, dead_code)]

use std::path::Path;
use std::sync::Arc;

use serde_json::Value;
use vd_contracts::{FontFile, PaperTheme};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::scene::*;

pub fn fonts() -> FontDb {
    // The bundled pack, in manifest order
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let manifest: Value = serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    // Each entry names its file, family and style
    let file = |entry: &Value| {
        let name = entry["file"].as_str().unwrap().to_owned();
        let style = serde_json::from_value(entry["style"].clone()).unwrap();
        let bytes = std::fs::read(root.join(&name)).unwrap().into();
        FontFile { id: name, family: entry["family"].as_str().unwrap().to_owned(), style, bytes }
    };
    let files: Vec<FontFile> = manifest["fonts"].as_array().unwrap().iter().map(file).collect();
    let mut db = FontDb::new();
    db.add(&files);
    db
}

fn num(v: &Value, key: &str) -> f64 {
    v[key].as_f64().unwrap_or_else(|| panic!("{key} in {v}"))
}

fn optional(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn paint(v: &Value, key: &str) -> Option<Paint> {
    let found = v.get(key)?;
    // A string is a solid colour, an object a gradient
    if let Some(color) = found.as_str() {
        return Some(Paint::Color(color.to_owned()));
    }
    // Each stop is a position and a colour
    let stops = found["stops"].as_array().unwrap().iter();
    let stops = stops.map(|s| GradientStop { pos: num(s, "pos"), color: text(s, "color").unwrap() }).collect();
    Some(Paint::Gradient(Gradient { angle: num(found, "angle"), stops }))
}

fn box_pt(v: &Value) -> BoxPt {
    BoxPt { x: num(v, "x"), y: num(v, "y"), w: num(v, "w"), h: num(v, "h") }
}

/// The pictures of an item: by name in random scenes, the one test picture in the export.
pub type Pictures<'a> = &'a dyn Fn(&Value) -> Arc<[u8]>;

fn kind(v: &Value, pictures: Pictures) -> ItemKind {
    // One arm per primitive of the scene
    match v["type"].as_str().unwrap() {
        // A box, filled, stroked or rounded
        "rect" => ItemKind::Rect(RectItem {
            x: num(v, "x"),
            y: num(v, "y"),
            w: num(v, "w"),
            h: num(v, "h"),
            fill: paint(v, "fill"),
            stroke: text(v, "stroke"),
            stroke_width: optional(v, "strokeWidth"),
            radius: optional(v, "radius"),
            dash: flag(v, "dash"),
        }),
        // A rule between two points
        "line" => ItemKind::Line(LineItem {
            x1: num(v, "x1"),
            y1: num(v, "y1"),
            x2: num(v, "x2"),
            y2: num(v, "y2"),
            color: text(v, "color").unwrap(),
            width: num(v, "width"),
            dash: flag(v, "dash"),
        }),
        // Path data as written
        "path" => ItemKind::Path(PathItem {
            d: text(v, "d").unwrap(),
            fill: paint(v, "fill"),
            stroke: text(v, "stroke"),
            stroke_width: optional(v, "strokeWidth"),
            dash: flag(v, "dash"),
        }),
        // Text has its own builder
        "text" => ItemKind::Text(text_item(v)),
        // Anything else is a picture, whose bytes the caller supplies
        _ => ItemKind::Image(ImageItem {
            x: num(v, "x"),
            y: num(v, "y"),
            w: num(v, "w"),
            h: num(v, "h"),
            mime: text(v, "mime").unwrap(),
            bytes: pictures(v),
            crop: v.get("crop").map(|c| Crop { l: num(c, "l"), t: num(c, "t"), r: num(c, "r"), b: num(c, "b") }),
            flip_h: flag(v, "flipH"),
            flip_v: flag(v, "flipV"),
            alpha: optional(v, "alpha"),
            pixels: None,
        }),
    }
}

// Optional fields stay absent
fn text_item(v: &Value) -> TextItem {
    // The font is a nested object
    let font = &v["font"];
    // An anchor that is not named is the start
    let anchor = text(v, "anchor").map(|a| match a.as_str() {
        "middle" => Anchor::Middle,
        "end" => Anchor::End,
        _ => Anchor::Start,
    });
    // The underline styles by name
    let underline_style = text(v, "underlineStyle").map(|s| match s.as_str() {
        "words" => UnderlineStyle::Words,
        "double" => UnderlineStyle::Double,
        "thick" => UnderlineStyle::Thick,
        "dotted" => UnderlineStyle::Dotted,
        "dashed" => UnderlineStyle::Dashed,
        "wavy" => UnderlineStyle::Wavy,
        _ => UnderlineStyle::Single,
    });
    TextItem {
        x: num(v, "x"),
        y: num(v, "y"),
        text: text(v, "text").unwrap(),
        font: FontSpec {
            family: text(font, "family").unwrap(),
            size: num(font, "size"),
            bold: flag(font, "bold"),
            italic: flag(font, "italic"),
        },
        color: text(v, "color").unwrap(),
        width: num(v, "width"),
        underline: flag(v, "underline"),
        strike: flag(v, "strike"),
        anchor,
        stretch: optional(v, "stretch"),
        tracking: optional(v, "tracking"),
        underline_style,
        // Decorations and rotation
        underline_color: text(v, "underlineColor"),
        rotate: optional(v, "rotate"),
        // The turning point of rotated text
        origin: v.get("origin").map(|o| (num(o, "x"), num(o, "y"))),
    }
}

fn item(v: &Value, pictures: Pictures) -> SceneItem {
    // The primitive, then what any item may carry
    let mut out = SceneItem::from(kind(v, pictures));
    out.shape = v.get("shape").and_then(Value::as_u64).map(|s| u32::try_from(s).unwrap());
    out.shadow = v.get("shadow").map(|s| Shadow {
        dx: num(s, "dx"),
        dy: num(s, "dy"),
        blur: num(s, "blur"),
        color: text(s, "color").unwrap(),
    });
    // Effects
    out.glow = v.get("glow").map(|g| Glow { radius: num(g, "radius"), color: text(g, "color").unwrap() });
    out.clip = v.get("clip").map(box_pt);
    out.soft_edge = optional(v, "softEdge");
    // The mirrored copy under a shape
    out.reflection = v.get("reflection").map(|r| Reflection {
        blur: num(r, "blur"),
        start_a: num(r, "startA"),
        end_a: num(r, "endA"),
        end_pos: num(r, "endPos"),
        dist: num(r, "dist"),
        scale: num(r, "scale"),
    });
    out
}

// Items keep their order
pub fn scene(v: &Value, pictures: Pictures) -> Scene {
    Scene {
        // The size in points and the optional background
        width: num(v, "width"),
        height: num(v, "height"),
        background: text(v, "background"),
        items: v["items"].as_array().unwrap().iter().map(|i| item(i, pictures)).collect(),
    }
}

pub fn paper(v: &Value) -> PaperTheme {
    v.get("paper").map_or(PaperTheme::Light, |p| serde_json::from_value(p.clone()).unwrap())
}

// Visibility, opacity and the transform
pub fn state(v: &Value) -> ShapeState {
    // The patterned mask of a wipe or dissolve
    let mask = v.get("mask").map(|m| ShapeMask {
        kind: match m["kind"].as_str().unwrap() {
            "box" => MaskKind::Box,
            "circle" => MaskKind::Circle,
            "diamond" => MaskKind::Diamond,
            "plus" => MaskKind::Plus,
            "split" => MaskKind::Split,
            "wheel" => MaskKind::Wheel,
            "wedge" => MaskKind::Wedge,
            "blinds" => MaskKind::Blinds,
            "checker" => MaskKind::Checker,
            "bars" => MaskKind::Bars,
            _ => MaskKind::Dissolve,
        },
        frac: num(m, "frac"),
        inward: flag(m, "inward"),
        vertical: flag(m, "vertical"),
        spokes: m.get("spokes").and_then(Value::as_u64).map(|s| u32::try_from(s).unwrap()),
    });
    // Emphasis tints
    let tint = |t: &Value| Tint {
        op: match t["op"].as_str().unwrap() {
            // The three operations
            "gray" => TintOp::Gray,
            "invert" => TintOp::Invert,
            _ => TintOp::To,
        },
        color: text(t, "color"),
        f: num(t, "f"),
        // Which paints are tinted
        parts: match t["parts"].as_str().unwrap() {
            "fill" => TintParts::Fill,
            "line" => TintParts::Line,
            "text" => TintParts::Text,
            _ => TintParts::All,
        },
    };
    // The clip rectangle is four fractions of the box
    let fraction = |c: &Value, i: usize| c[i].as_f64().unwrap();
    ShapeState {
        visible: flag(v, "visible"),
        opacity: num(v, "opacity"),
        dx: num(v, "dx"),
        dy: num(v, "dy"),
        sx: num(v, "sx"),
        sy: num(v, "sy"),
        rotate: num(v, "rotate"),
        // What clips, masks and tints
        clip: v.get("clip").map(|c| [0, 1, 2, 3].map(|i| fraction(c, i))),
        mask,
        shape_box: v.get("box").map(box_pt),
        tints: v.get("tints").map_or_else(Vec::new, |t| t.as_array().unwrap().iter().map(tint).collect()),
    }
}
