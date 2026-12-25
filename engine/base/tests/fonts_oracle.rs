//! Fonts, measurement, bidi and embedded fonts against the answers `$SRC` gave (`data/generate-fonts.ts`).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

mod common;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use vd_contracts::{FontFile, FontStyle};
use vd_engine_base::crypto::sha256;
use vd_engine_base::fonts::bidi::{self, Class};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::fonts::embedded::{deobfuscate_font, embedded_sfnt, font_key};
use vd_engine_base::fonts::truetype::Font;
use vd_engine_base::js::number_to_string;
use vd_engine_base::scene::FontSpec;

/// The code points recorded for hand-built and damaged fonts.
const CODES: [u32; 26] = [
    0, 1, 32, 65, 66, 67, 68, 96, 97, 98, 99, 100, 255, 256, 0x2013, 0x4e00, 0x4e01, 0x4e02, 0xf041, 0xf043, 0xf044,
    0xffff, 0x10000, 0x1f600, 0x1f601, 0x1f602,
];
const CLASS_NAMES: [(&str, Class); 13] = [
    ("L", Class::L),
    ("R", Class::R),
    ("AL", Class::Al),
    ("EN", Class::En),
    ("ES", Class::Es),
    ("ET", Class::Et),
    ("AN", Class::An),
    ("CS", Class::Cs),
    ("NSM", Class::Nsm),
    ("B", Class::B),
    ("S", Class::S),
    ("WS", Class::Ws),
    ("ON", Class::On),
];

/// Every recorded case: the committed sample, or the file named by `VD_FONT_CASES`.
fn cases(kinds: &[&str]) -> Vec<Value> {
    let full = std::env::var("VD_FONT_CASES").ok();
    let text = std::fs::read_to_string(full.map_or_else(|| common::data("fonts.jsonl"), Into::into)).unwrap();
    // One JSON object a line
    let parsed = text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap());
    parsed.filter(|case| kinds.contains(&case["kind"].as_str().unwrap())).collect()
}

fn pack_bytes(file: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/files").join(file);
    std::fs::read(path).unwrap()
}

/// The bundled pack as the manifest lists it.
fn pack() -> Vec<FontFile> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/manifest.json");
    let manifest: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    // Id, family, style and bytes of each entry
    let file = |entry: &Value| {
        let name = entry["file"].as_str().unwrap();
        let style = serde_json::from_value(entry["style"].clone()).unwrap();
        let family = entry["family"].as_str().unwrap().to_owned();
        let bytes = pack_bytes(name.strip_prefix("files/").unwrap()).into();
        FontFile { id: name.to_owned(), family, style, bytes }
    };
    // In manifest order, as the generator added them
    manifest["fonts"].as_array().unwrap().iter().map(file).collect()
}

fn font_file(id: &str, family: &str, style: FontStyle, bytes: Vec<u8>) -> FontFile {
    FontFile { id: id.to_owned(), family: family.to_owned(), style, bytes: bytes.into() }
}

fn short_hash(text: &str) -> String {
    sha256(text.as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect()
}

fn join<T: ToString>(values: impl IntoIterator<Item = T>) -> String {
    values.into_iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")
}

fn outline_text(font: &Font, glyph: u16) -> String {
    let Some(outline) = font.outline(glyph) else { return "-".to_owned() };
    // Numbers printed as JavaScript prints them
    let contour = |points: &Vec<vd_engine_base::fonts::truetype::Point>| {
        let text = |p: &vd_engine_base::fonts::truetype::Point| {
            format!("{},{},{}", number_to_string(p.x), number_to_string(p.y), u8::from(p.on))
        };
        points.iter().map(text).collect::<Vec<_>>().join(" ")
    };
    // A bar between contours
    outline.iter().map(contour).collect::<Vec<_>>().join("|")
}

/// What the generator records of a font.
fn summary(bytes: Vec<u8>, lenient: bool, all: bool) -> Value {
    // A refusal is an answer of its own
    let Ok(font) = Font::parse(bytes.into(), lenient) else { return json!({ "error": true }) };
    let codes: Vec<u32> = if all { (0..0x20000).collect() } else { CODES.to_vec() };
    let glyphs: Vec<u16> = codes.iter().map(|&c| font.glyph_id(c)).collect();
    // Without `all`: the first glyphs and those the sample characters use
    let mut gids: Vec<u32> = if all { (0..u32::from(font.num_glyphs)).collect() } else { (0..6).collect() };
    if !all {
        for &g in &glyphs {
            let g = u32::from(g);
            if !gids.contains(&g) {
                gids.push(g);
            }
        }
        gids.retain(|&g| g < u32::from(font.num_glyphs) + 2);
    }
    // Ids past the count are asked for too
    let gid = |g: &u32| u16::try_from(*g).unwrap_or(u16::MAX);
    // Kerning over pairs of common characters, or of all the sample
    let sample: Vec<u16> = if all {
        glyphs[32..127].iter().chain(&glyphs[0xc0..0x100]).copied().collect()
    } else {
        gids.iter().map(gid).collect()
    };
    let kerning = sample.iter().flat_map(|&a| sample.iter().map(move |&b| (a, b)));
    // The raw lookups of each subtable the generator asked for
    let raw: Vec<Value> = [(0, 3), (1, 0), (3, 0), (3, 1), (3, 10), (9, 9)]
        .iter()
        .map(|&(p, e)| {
            let ids = || CODES.iter().map(|&c| font.cmap_lookup(p, e, c));
            if font.has_cmap(p, e) { json!(short_hash(&join(ids()))) } else { Value::Null }
        })
        .collect();
    json!({
        "family": font.family, "bold": font.bold, "italic": font.italic,
        "metrics": [i32::from(font.units_per_em), i32::from(font.ascender), i32::from(font.descender), i32::from(font.line_gap), i32::from(font.num_glyphs)],
        "kerned": font.has_kerning(),
        "glyphs": short_hash(&join(&glyphs)),
        "advances": short_hash(&join(gids.iter().map(|g| font.advance(gid(g))))),
        "outlines": short_hash(&gids.iter().map(|g| outline_text(&font, gid(g))).collect::<Vec<_>>().join(";")),
        "kerning": short_hash(&join(kerning.map(|(a, b)| font.kerning(a, b)))),
        "raw": raw,
    })
}

/// The hand-built fonts by name, from the recorded cases.
fn hand_built() -> HashMap<String, Vec<u8>> {
    let fonts = cases(&["font"]);
    let named = fonts.iter().filter(|c| c["lenient"] == false);
    named.map(|c| (c["name"].as_str().unwrap().to_owned(), common::field_bytes(c, "bytes"))).collect()
}

#[test]
fn fonts_every_pack_file_parses_and_reads_as_v1() {
    let found = cases(&["pack"]);
    assert_eq!(found.len(), pack().len(), "one case for every file of the manifest");
    // Every character up to 0x1FFFF, every advance and every outline
    for case in found {
        let file = case["file"].as_str().unwrap();
        assert_eq!(summary(pack_bytes(file), false, true), case["want"], "{file}");
    }
}

#[test]
fn fonts_hand_built_fonts_read_as_v1() {
    let found = cases(&["font"]);
    assert!(found.len() >= 38);
    // Strict and lenient for every variant
    for case in found {
        // The recorded flag says which parse the answer is from
        let lenient = case["lenient"] == true;
        let got = summary(common::field_bytes(&case, "bytes"), lenient, false);
        assert_eq!(got, case["want"], "{} lenient={lenient}", case["name"]);
    }
}

#[test]
fn fonts_damaged_copies_fail_or_read_as_v1() {
    let synth = hand_built();
    let carlito = pack_bytes("Carlito-Regular.ttf");
    // Collected, so one run shows how many differ
    let mut differences = Vec::new();
    let found = cases(&["damaged"]);
    // Every damaged copy must answer as v1.0 did
    assert!(found.len() > 300);
    // Rebuild the damaged bytes: cut, then change
    for case in &found {
        let base = case["base"].as_str().unwrap();
        let mut bytes = synth.get(base).unwrap_or(&carlito).clone();
        bytes.truncate(case["length"].as_u64().unwrap() as usize);
        for change in case["patch"].as_array().unwrap() {
            bytes[change[0].as_u64().unwrap() as usize] = change[1].as_u64().unwrap() as u8;
        }
        let got = summary(bytes, false, false);
        if got != case["want"] {
            differences.push(format!("{base} {} {}: {got} want {}", case["length"], case["patch"], case["want"]));
        }
    }
    assert!(
        differences.is_empty(),
        "{} of {}: {:?}",
        differences.len(),
        found.len(),
        &differences[..differences.len().min(6)]
    );
}

// v1.0: [F-PERF-02]
#[test]
fn fonts_measurement_and_substitution_match_v1() {
    let mut full = FontDb::new();
    assert_eq!(full.add(&pack()), 22);
    let full = Arc::new(full);
    let synth = hand_built()["plain"].clone();
    // Databases that hold only part of the pack
    let only = |keep: &dyn Fn(&FontFile) -> bool| {
        let mut db = FontDb::new();
        db.add(&pack().into_iter().filter(|f| keep(f)).collect::<Vec<_>>());
        Arc::new(db)
    };
    let mut alone = FontDb::new();
    alone.add(&[font_file("s", "Synth", FontStyle::Regular, synth)]);
    // The same databases the generator built
    let child = full.with_document_fonts(&[
        font_file("a", "Fancy Embedded", FontStyle::Italic, pack_bytes("Carlito-Regular.ttf")),
        font_file("b", "Arial", FontStyle::Bold, pack_bytes("Caladea-Bold.ttf")),
    ]);
    let sets = HashMap::from([
        ("pack", full.clone()),
        ("regular", only(&|f| f.family == "Carlito" && f.style == FontStyle::Regular)),
        ("none", Arc::new(FontDb::new())),
        ("text", only(&|f| !f.family.starts_with("Noto"))),
        ("child", child),
        ("synth", Arc::new(alone)),
    ]);
    // The texts are stored once
    let texts = &cases(&["texts"])[0]["texts"];
    let found = cases(&["db", "missing"]);
    assert!(found.len() > 100);
    // Missing families, then face, widths and line metrics
    for case in found {
        let db = &sets[case["set"].as_str().unwrap()];
        if case["kind"] == "missing" {
            let asked: Vec<&str> = case["asked"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
            assert_eq!(json!(db.missing(asked.iter().chain(&asked).copied())), case["want"], "{case}");
            continue;
        }
        let family = case["family"].as_str().unwrap().to_owned();
        let (bold, italic) = (case["bold"] == true, case["italic"] == true);
        let face = db.resolve(&family, bold, italic);
        let face =
            face.map(|f| json!([f.font.family, f.font.bold, f.font.italic, f.synthetic_bold, f.synthetic_italic]));
        assert_eq!(face.unwrap_or(Value::Null), case["face"], "{case}");
        let spec = FontSpec { family, size: case["size"].as_f64().unwrap(), bold, italic };
        // Widths are compared as JavaScript prints them, so a difference of one unit in the last place fails
        for (text, want) in texts.as_array().unwrap().iter().zip(case["texts"].as_array().unwrap()) {
            let text = text.as_str().unwrap();
            let widths = std::iter::once(db.measure(text, &spec)).chain(db.edges(text, &spec));
            let line = join(widths.map(number_to_string));
            assert_eq!(json!(short_hash(&line)), *want, "{case} {text:?} gave {line}");
        }
        // Ascent, descent and line gap
        let v = db.vertical(&spec);
        let vertical = join([v.ascent, v.descent, v.line_gap].map(number_to_string));
        assert_eq!(json!(vertical), case["vertical"], "{case}");
    }
}

fn classes_of(text: &str) -> Vec<Class> {
    text.chars().map(bidi::bidi_class).collect()
}

/// Ported: `bidi.test.ts` case 1.
// v1.0: [F-WORD-26]
#[test]
fn fonts_bidi_classifies_characters_and_resolves_levels() {
    use Class::{Al, An, Cs, En, Et, L, Nsm, R, Ws};
    assert_eq!(classes_of("aא١1 ,%"), [L, R, An, En, Ws, Cs, Et]);
    assert_eq!(bidi::bidi_class('\u{0627}'), Al);
    assert_eq!(bidi::bidi_class('\u{05b0}'), Nsm);
    assert!(!bidi::needs_bidi("plain text 123"));
    assert!(bidi::needs_bidi("abc שלום"));
    // Hebrew inside English: the Hebrew word is level 1, the spaces follow the paragraph
    assert_eq!(bidi::bidi_levels(&classes_of("ab אב cd"), 0), [0, 0, 0, 1, 1, 0, 0, 0]);
    // Numbers in a right-to-left paragraph stay left-to-right and keep their sign
    assert_eq!(bidi::bidi_levels(&classes_of("אב 50%"), 1), [1, 1, 1, 2, 2, 2]);
    // Trailing spaces return to the paragraph level
    assert_eq!(bidi::bidi_levels(&classes_of("אב  "), 0), [1, 1, 0, 0]);
}

/// Ported: `bidi.test.ts` case 2.
// v1.0: [F-WORD-26]
#[test]
fn fonts_bidi_orders_lines_visually_and_mirrors_brackets() {
    let visual = |text: &str, para: u8| -> String {
        let chars: Vec<char> = text.chars().collect();
        let levels = bidi::bidi_levels(&classes_of(text), para);
        bidi::visual_order(&levels).into_iter().map(|i| chars[i]).collect()
    };
    assert_eq!(visual("abc אבג def", 0), "abc גבא def");
    assert_eq!(visual("אבג def", 1), "def גבא");
    // A number inside right-to-left text reads left to right
    assert_eq!(visual("שנה 2024 טובה", 1), "הבוט 2024 הנש");
    // Brackets are mirrored; marks stay after their base letter
    assert_eq!(bidi::reverse_run("(אב)"), "(בא)");
    assert_eq!(bidi::reverse_run("אְב"), "באְ");
}

#[test]
fn fonts_bidi_matches_v1_on_every_code_point_and_random_runs() {
    // Class names as the generator wrote them
    let name = |class: Class| CLASS_NAMES.iter().find(|(_, c)| *c == class).unwrap().0;
    let mut runs: Vec<(u32, u32, Class)> = Vec::new();
    // Surrogates are not characters
    // Every code point, as runs of one class
    for c in (0..=0x10_ffff).filter_map(char::from_u32) {
        let class = bidi::bidi_class(c);
        match runs.last_mut() {
            Some(last) if last.2 == class => last.1 = u32::from(c),
            _ => runs.push((u32::from(c), u32::from(c), class)),
        }
    }
    let text = runs.iter().map(|&(a, b, c)| format!("{a},{b},{}", name(c))).collect::<Vec<_>>().join(";");
    assert_eq!(json!(short_hash(&text)), cases(&["classes"])[0]["hash"]);
    let found = cases(&["levels", "reverse"]);
    assert!(found.len() > 800);
    // Random class sequences and random text
    for case in found {
        if case["kind"] == "reverse" {
            let text = case["text"].as_str().unwrap();
            assert_eq!(json!(bidi::reverse_run(text)), case["out"], "{text:?}");
            assert_eq!(json!(bidi::needs_bidi(text)), case["needs"], "{text:?}");
            continue;
        }
        let class = |v: &Value| CLASS_NAMES.iter().find(|(n, _)| *n == v.as_str().unwrap()).unwrap().1;
        let classes: Vec<Class> = case["classes"].as_array().unwrap().iter().map(class).collect();
        let levels = bidi::bidi_levels(&classes, case["para"].as_u64().unwrap() as u8);
        assert_eq!(json!(levels), case["levels"], "{case}");
        assert_eq!(json!(bidi::visual_order(&levels)), case["order"], "{case}");
    }
}

/// Ported: `fonts-embedded.test.ts` case 1.
// v1.0: [F-WORD-25]
#[test]
fn fonts_embedded_key_takes_the_guid_bytes_in_reverse() {
    let key = font_key("{0F1E2D3C-4B5A-6978-8796-A5B4C3D2E1F0}").unwrap();
    assert_eq!(key[..4], [0xf0, 0xe1, 0xd2, 0xc3]);
    assert_eq!(font_key("{not-a-guid}"), None);
}

#[test]
fn fonts_embedded_parts_match_v1() {
    let data: Vec<u8> = (0..40).collect();
    // The key and what XOR with it gives
    for case in cases(&["key"]) {
        let key = font_key(case["guid"].as_str().unwrap());
        let hex = key.map(|k| k.iter().map(|b| format!("{b:02x}")).collect::<String>());
        assert_eq!(json!(hex), case["out"], "{case}");
        if let Some(key) = key {
            assert_eq!(deobfuscate_font(&data, &key), common::field_bytes(&case, "turned"));
        }
    }
    // Plain fonts, Embedded OpenType wrappers and refusals
    let found = cases(&["sfnt"]);
    assert!(found.len() > 30);
    // Where the font lies inside the part, or none
    for case in found {
        let part = common::field_bytes(&case, "bytes");
        let got = embedded_sfnt(&part).map(|font| [font.as_ptr().addr() - part.as_ptr().addr(), font.len()]);
        assert_eq!(json!(got), case["want"], "{case}");
    }
}
