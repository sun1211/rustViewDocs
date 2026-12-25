//! P1-04: the image decoders and the metafile reader against what `$SRC` reads (`data/images.jsonl`, made by
//! `data/generate-images.ts`).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

use std::path::Path;

mod common;

use common::{data, field_bytes};
use serde_json::Value;
use sha2::{Digest, Sha256};
use vd_contracts::Bitmap;
use vd_engine_base::image::{
    JpegScale, MAX_IMAGE_PIXELS, MetaItem, MetaPicture, TextAlign, VerticalAlign, decode_image, image_size,
    metafile_items, parse_metafile, reduction_for,
};
use vd_engine_base::js::number_to_string as num;
use vd_engine_base::scene::{Anchor, BoxPt, ItemKind, Paint};
use vd_test_support::images::read_png;
use vd_test_support::oracle::{compared, compared_picture};

fn sha(bytes: &[u8]) -> String {
    // The first 16 hex digits, as the generator writes them
    Sha256::digest(bytes).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

fn pic(bitmap: Option<&Bitmap>) -> Value {
    // Size and pixels in one string; nothing for a refused picture
    bitmap.map_or(Value::Null, |b| Value::String(format!("{}x{}:{}", b.width, b.height, sha(&b.rgba))))
}

fn json(text: &str) -> String {
    // A string quoted as `JSON.stringify` quotes it
    Value::String(text.to_owned()).to_string()
}

fn rgba(c: [u8; 4]) -> String {
    c.map(|v| v.to_string()).join(",")
}

/// One line per item of the picture, every field in the generator's order.
fn picture_lines(picture: &MetaPicture) -> Vec<String> {
    // Numbers are printed as JavaScript prints them
    // Strings are quoted as JSON
    // Colours are four numbers, absent ones a dash
    let mut lines = vec![format!("size {} {}", num(picture.width), num(picture.height))];
    // Paths, bitmaps and text runs
    for item in &picture.items {
        lines.push(match item {
            MetaItem::Path { d, fill, stroke, even_odd } => {
                let fill = fill.map_or("-".to_owned(), rgba);
                let stroke = stroke.map_or("-".to_owned(), |(c, w)| format!("{}/{}", rgba(c), num(w)));
                format!("path {d}|{fill}|{stroke}|{even_odd}")
            }
            MetaItem::Bitmap { rect, image } => {
                let rect = rect.map(num).join(" ");
                format!("bitmap {rect} {}x{}:{}", image.width, image.height, sha(&image.rgba))
            }
            MetaItem::Text(run) => {
                // The alignments by the names v1.0 uses
                let halign = match run.halign {
                    TextAlign::Left => "left",
                    TextAlign::Center => "center",
                    TextAlign::Right => "right",
                };
                let valign = match run.valign {
                    VerticalAlign::Top => "top",
                    VerticalAlign::Baseline => "baseline",
                    VerticalAlign::Bottom => "bottom",
                };
                let place = [run.x, run.y, run.size].map(num).join(" ");
                format!(
                    "text {} {place} {} {} {} {} {} {} {halign} {valign}",
                    json(&run.text),
                    run.cell,
                    json(&run.font),
                    run.bold,
                    run.italic,
                    rgba(run.color),
                    num(run.angle)
                )
            }
        });
    }
    lines
}

/// One line per scene item of the picture drawn into a fixed box.
fn item_lines(picture: &MetaPicture) -> Vec<String> {
    // One box for every case, so only the picture differs
    // Paths carry their data and paint
    // Images carry their place; the pixels are checked above
    // Text carries every field the painter reads
    let frame = BoxPt { x: 10.0, y: 20.0, w: 300.0, h: 200.0 };
    let dash = |v: Option<String>| v.unwrap_or_else(|| "-".to_owned());
    // The same fields the generator writes for each kind
    metafile_items(picture, frame)
        .iter()
        .map(|item| match &item.kind {
            ItemKind::Path(p) => {
                let fill = p.fill.as_ref().map(|paint| match paint {
                    Paint::Color(c) => c.clone(),
                    other => format!("{other:?}"),
                });
                let width = p.stroke_width.map(num);
                format!("item path {}|{}|{}|{}", p.d, dash(fill), dash(p.stroke.clone()), dash(width))
            }
            ItemKind::Image(i) => {
                format!("item image {} {}", [i.x, i.y, i.w, i.h].map(num).join(" "), i.mime)
            }
            ItemKind::Text(t) => {
                let anchor = t.anchor.map(|a| match a {
                    Anchor::Start => "start".to_owned(),
                    Anchor::Middle => "middle".to_owned(),
                    Anchor::End => "end".to_owned(),
                });
                let origin = t.origin.map(|(x, y)| format!("{},{}", num(x), num(y)));
                format!(
                    "item text {} {} {} {} {} {} {} {} {} {} {} {}",
                    num(t.x),
                    num(t.y),
                    json(&t.text),
                    json(&t.font.family),
                    num(t.font.size),
                    t.font.bold,
                    t.font.italic,
                    t.color,
                    num(t.width),
                    dash(anchor),
                    dash(t.rotate.map(num)),
                    dash(origin)
                )
            }
            other => format!("unexpected {other:?}"),
        })
        .collect()
}

/// What this port answers for one case, in the generator's form.
fn answer(case: &Value, bytes: &[u8]) -> Value {
    // A refused input is null
    let max = case["max"].as_u64().unwrap_or(MAX_IMAGE_PIXELS);
    // A JPEG at all four scales, another image once, a metafile as lines
    match case["kind"].as_str().unwrap() {
        "jpeg" => Value::Array(
            [JpegScale::Full, JpegScale::Half, JpegScale::Quarter, JpegScale::Eighth]
                .map(|scale| pic(decode_image(bytes, max, scale).as_ref()))
                .to_vec(),
        ),
        "image" => pic(decode_image(bytes, max, JpegScale::Full).as_ref()),
        _ => parse_metafile(bytes).map_or(Value::Null, |p| {
            let mut lines = picture_lines(&p);
            lines.extend(item_lines(&p));
            serde_json::json!(lines)
        }),
    }
}

/// Whether two lines say the same, numbers to 12 significant digits. Arcs and angles come from `sin`, `cos`, `tan`
/// and `atan2`, whose last digit differs between V8 and `libm`.
fn same_text(a: &str, b: &str) -> bool {
    // Separators of the lines and of path data
    let split = |s: &'static [char], t: &str| t.split(s).map(str::to_owned).collect::<Vec<_>>();
    const BETWEEN: &[char] = &[' ', ',', '|', '/', 'M', 'L', 'C', 'Z'];
    let (a, b) = (split(BETWEEN, a), split(BETWEEN, b));
    // The same tokens, each equal as text or as a number
    a.len() == b.len()
        && a.iter().zip(&b).all(|(x, y)| {
            x == y
                || matches!((x.parse::<f64>(), y.parse::<f64>()), (Ok(x), Ok(y)) if (x - y).abs() <= 1e-12 * x.abs().max(y.abs()))
        })
}

fn same(got: &Value, want: &Value) -> bool {
    // Metafiles answer with lines, everything else exactly
    match (got, want) {
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::String(a), Value::String(b)) => same_text(a, b),
        _ => got == want,
    }
}

/// The compressed bytes of a PNG: its data chunks joined.
fn png_data(bytes: &[u8]) -> Vec<u8> {
    // Length, type, data, checksum
    // A cut chunk keeps what there is
    let (mut at, mut data) = (8, Vec::new());
    while let Some(head) = bytes.get(at..at + 8) {
        let len = u32::from_be_bytes(head[..4].try_into().unwrap()) as usize;
        if &head[4..] == b"IDAT" {
            data.extend_from_slice(&bytes[at + 8..bytes.len().min(at + 8 + len)]);
        }
        if &head[4..] == b"IEND" {
            break;
        }
        at += 12 + len;
    }
    data
}

/// The code size and frame pixels of a GIF's first image.
fn gif_frame(bytes: &[u8]) -> Option<(u8, u64)> {
    let table = |flags: u8| if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let mut at = 13 + table(*bytes.get(10)?);
    // Past the extensions
    while *bytes.get(at)? == 0x21 {
        at += 2;
        while let Some(&len) = bytes.get(at).filter(|&&len| len > 0) {
            at += usize::from(len) + 1;
        }
        at += 1;
    }
    (bytes.get(at) == Some(&0x2c)).then(|| {
        // A file cut inside the descriptor reads as the decoder reads it: missing bytes are zero
        let byte = |i: usize| bytes.get(at + i).copied().unwrap_or(0);
        let side = |i: usize| u64::from(u16::from_le_bytes([byte(i), byte(i + 1)]));
        (bytes.get(at + 10 + table(byte(9))).copied().unwrap_or(2), side(5) * side(7))
    })
}

/// The deliberate differences, each judged from the input bytes; all are damaged files. A PNG whose compressed stream
/// is broken is refused (`$SRC`'s inflate reads an empty or mis-sized block and draws what it has). A GIF frame larger
/// than the pixel budget is refused, and a code size the format does not allow draws colour 0.
fn deliberate(bytes: &[u8], max: u64, got: &Value) -> Option<&'static str> {
    // The PNG rule needs a refusal and a stream a strict inflate rejects
    // The GIF rules read the first frame
    if bytes.starts_with(&[0x89, 0x50]) && got.is_null() {
        let data = png_data(bytes);
        let stream = data.get(2..data.len().saturating_sub(4)).unwrap_or_default();
        return miniz_oxide::inflate::decompress_to_vec_with_limit(stream, 1 << 24)
            .is_err()
            .then_some("broken PNG stream");
    }
    let (min_code, pixels) = bytes.starts_with(b"GIF").then(|| gif_frame(bytes)).flatten()?;
    match () {
        () if pixels > max && got.is_null() => Some("GIF frame over the budget"),
        () if min_code > 11 => Some("GIF code size over 11"),
        () => None,
    }
}

/// Runs every case of a file; returns the number of cases and the names of those that differ.
fn run(path: &Path) -> (usize, Vec<String>) {
    // One case a line
    // A pixel difference needs a stated cause
    // Sizes and reductions have no exceptions
    let file = std::fs::read_to_string(path).unwrap();
    let mut differences = Vec::new();
    let mut excused = std::collections::BTreeMap::<&str, usize>::new();
    let mut count = 0;
    for line in file.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let bytes = field_bytes(&case, "bytes");
        let got = answer(&case, &bytes);
        count += 1;
        // The size and the reduction are recorded for the non-JPEG images and real files
        let size = case.get("size").map(|_| image_size(&bytes).map(|(w, h)| [w, h]));
        let reductions = case.get("reduction").map(|_| {
            [(3.0, 2.0, [0.0; 4]), (40.0, 40.0, [0.25, 0.0, 0.25, 0.5])]
                .map(|(w, h, crop)| reduction_for(&bytes, w, h, crop).denominator())
        });
        let max = case["max"].as_u64().unwrap_or(MAX_IMAGE_PIXELS);
        let pixels = same(&got, &case["out"]);
        let excuse = (!pixels).then(|| deliberate(&bytes, max, &got)).flatten();
        if let Some(reason) = excuse {
            *excused.entry(reason).or_default() += 1;
        }
        let equal = (pixels || excuse.is_some())
            && size.is_none_or(|s| serde_json::json!(s) == case["size"])
            && reductions.is_none_or(|r| serde_json::json!(r) == case["reduction"]);
        if !equal {
            differences.push(format!("{}: port {got} v1.0 {}", case["name"], case["out"]));
        }
    }
    println!("images: deliberate differences {excused:?}");
    (count, differences)
}

fn check(path: &Path, at_least: usize) {
    // No difference, and a full file
    let (count, differences) = run(path);
    println!("images: {count} cases, {} differences", differences.len());
    // The first few are enough to start looking
    let shown: Vec<String> = differences
        .iter()
        .take(std::env::var("VD_SHOW").ok().and_then(|v| v.parse().ok()).unwrap_or(5))
        .map(|d| d.chars().take(600).collect())
        .collect();
    assert!(differences.is_empty(), "{} of {count} differ:\n{}", differences.len(), shown.join("\n"));
    assert!(count >= at_least, "only {count} cases");
}

// v1.0: [F-PERF-10]
#[test]
fn image_sample_cases_equal_v1() {
    check(&data("images.jsonl"), 500);
}

#[test]
#[ignore = "needs VD_IMAGE_CASES=<full file from generate-images.ts>"]
fn image_full_cases_equal_v1() {
    let path = std::env::var("VD_IMAGE_CASES").unwrap();
    check(Path::new(&path), 30_000);
}

#[test]
fn image_corpus_decodes_byte_equal_to_the_oracle() {
    // A refusal must match too
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let (mut count, mut refused) = (0, 0);
    // Every picture of the corpus has v1.0's answer beside it: its size and pixels, or that it was not decoded
    for entry in std::fs::read_dir(fixtures.join("corpus/images")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let folder = fixtures.join("oracle/images").join(&name);
        compared(&format!("images/{name}"));
        let info: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("info.json")).unwrap()).unwrap();
        let got = decode_image(&std::fs::read(&path).unwrap(), MAX_IMAGE_PIXELS, JpegScale::Full);
        if info.get("error").is_some() {
            assert!(got.is_none(), "{name}: v1.0 did not decode it");
            refused += 1;
            continue;
        }
        let got = got.unwrap();
        assert_eq!(serde_json::json!({ "width": got.width, "height": got.height }), info, "{name}");
        // Pictures too large to commit have only their size recorded
        if folder.join("image.png").exists() {
            assert!(got.rgba == read_png(&folder.join("image.png")).unwrap().rgba, "{name}: pixels differ");
            compared_picture(&name, 0.0);
            count += 1;
        }
    }
    println!("images: {count} corpus files equal to the oracle, {refused} refused as by v1.0");
    assert!(count >= 40, "only {count} files");
}
