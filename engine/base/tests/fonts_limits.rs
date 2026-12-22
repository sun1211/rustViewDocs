//! Hostile fonts stay cheap, and the fast paths of measurement give the numbers of the plain definitions.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::time::Duration;

use vd_contracts::{FontFile, FontStyle};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::fonts::truetype::Font;
use vd_engine_base::scene::FontSpec;

/// A font with the given glyphs: only the tables the reader needs.
fn font(glyphs: &[Vec<u8>]) -> Vec<u8> {
    // Big-endian words, as the file format stores them
    let words = |values: &[u16]| values.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>();
    let mut head = vec![0; 54];
    head[50..52].copy_from_slice(&1u16.to_be_bytes());
    let mut loca = 0u32.to_be_bytes().to_vec();
    let mut glyf = Vec::new();
    // Long offsets, one past each glyph
    for glyph in glyphs {
        glyf.extend_from_slice(glyph);
        loca.extend(u32::try_from(glyf.len()).unwrap().to_be_bytes());
    }
    let mut maxp = words(&[0, 0x5000]);
    maxp.extend(words(&[u16::try_from(glyphs.len()).unwrap()]));
    // The six tables; no `cmap`, so only a lenient parse takes the font
    let tables: [(&[u8; 4], Vec<u8>); 6] = [
        (b"head", head),
        (b"hhea", vec![0; 36]),
        (b"maxp", maxp),
        (b"hmtx", vec![0; 4]),
        (b"loca", loca),
        (b"glyf", glyf),
    ];
    // Directory: version, table count, three search fields nobody reads
    let mut out = words(&[1, 0, 6, 0, 0, 0]);
    let mut offset = 12 + 16 * tables.len();
    for (tag, data) in &tables {
        out.extend_from_slice(*tag);
        for value in [0, offset, data.len()] {
            out.extend(u32::try_from(value).unwrap().to_be_bytes());
        }
        offset += data.len();
    }
    // Then the tables themselves, in directory order
    for (_, data) in tables {
        out.extend(data);
    }
    out
}

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// A composite glyph made of `parts` copies of `glyph`.
fn composite(glyph: u16, parts: usize) -> Vec<u8> {
    let mut out = words(&[0xffff, 0, 0, 0, 0]);
    // Every part but the last says another follows
    for part in 0..parts {
        let more = if part + 1 < parts { 0x20 } else { 0 };
        out.extend(words(&[more | 0x02, glyph, 0]));
    }
    out
}

/// A simple glyph of `points` points at one place, with the contour ends given.
fn simple(ends: &[u16], points: usize) -> Vec<u8> {
    let mut out = words(&[u16::try_from(ends.len()).unwrap(), 0, 0, 0, 0]);
    out.extend(words(ends));
    out.extend(words(&[0]));
    // Flag 0x31: on the curve, x and y repeat; 0x08 repeats it
    // Runs of at most 256 points
    let mut left = points;
    while left > 0 {
        let run = left.min(256);
        out.extend([0x39, u8::try_from(run - 1).unwrap()]);
        left -= run;
    }
    out
}

/// The points of glyph 0's outline; fails, and does not hang, when decoding takes long.
fn outline_in_time(glyphs: &[Vec<u8>]) -> Option<usize> {
    let font = Font::parse(font(glyphs).into(), true).unwrap();
    let (done, wait) = std::sync::mpsc::channel();
    // On its own thread, so a missing limit cannot stall the run
    std::thread::spawn(move || done.send(font.outline(0).map(|o| o.iter().map(Vec::len).sum())));
    wait.recv_timeout(Duration::from_secs(5)).expect("the limits must stop it early")
}

#[test]
fn fonts_composite_cycle_is_cut_off() {
    // One part of itself: nothing to draw, after six levels
    assert_eq!(outline_in_time(&[composite(0, 1)]), Some(0));
    // Sixty-four parts of itself would be 64 to the 7th steps without the total limit
    assert_eq!(outline_in_time(&[composite(0, 64)]), None);
}

#[test]
fn fonts_composite_that_copies_a_large_glyph_is_cut_off() {
    let large = simple(&[9_999], 10_000);
    // Twenty copies are the limit of 200,000 points and contours; one more part is over it
    assert_eq!(outline_in_time(&[composite(1, 19), large.clone()]), Some(190_000));
    assert_eq!(outline_in_time(&[composite(1, 20), large]), None);
}

#[test]
fn fonts_contour_ends_that_go_backwards_cannot_multiply_the_points() {
    // Contour ends that alternate between the last point and the first make half the contours copy every point
    let mut ends: Vec<u16> = (0..2_000).flat_map(|_| [0, 9_999]).collect();
    ends.push(9_999);
    assert_eq!(outline_in_time(&[simple(&ends, 10_000)]), None);
    // Just under the limit of 20,000 points over all contours a glyph is read
    assert_eq!(outline_in_time(&[simple(&[9_999, 0, 9_999], 10_000)]), Some(19_999));
    assert_eq!(outline_in_time(&[simple(&[9_999, 0, 9_999, 0, 9_999], 10_000)]), None);
    // One contour of the most points a glyph may have, and one more
    assert_eq!(outline_in_time(&[simple(&[20_000], 20_001)]), None);
    assert_eq!(outline_in_time(&[simple(&[19_999], 20_000)]), Some(20_000));
}

#[test]
fn fonts_a_font_with_no_glyphs_reads_as_empty() {
    let font = Font::parse(font(&[]).into(), true).unwrap();
    assert_eq!((font.num_glyphs, font.glyph_id(65)), (0, 0));
    assert!(font.outline(0).is_none());
    // Without a usable character map only a lenient parse accepts it
    assert!(Font::parse(self::font(&[]).into(), false).is_err());
}

#[test]
fn fonts_empty_and_short_bytes_are_refused() {
    // Every length up to past the table directory
    for length in 0..64 {
        assert!(Font::parse(vec![0xff; length].into(), true).is_err(), "{length}");
        assert!(Font::parse(vec![0; length].into(), false).is_err(), "{length}");
    }
}

fn pack() -> Vec<FontFile> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/files");
    // Real faces of the bundled pack
    let file = |name: &str, family: &str, style| {
        let bytes = std::fs::read(folder.join(name)).unwrap().into();
        FontFile { id: name.to_owned(), family: family.to_owned(), style, bytes }
    };
    // A regular face, a bold italic one and a serif
    vec![
        file("Carlito-Regular.ttf", "Carlito", FontStyle::Regular),
        file("Carlito-BoldItalic.ttf", "Carlito", FontStyle::BoldItalic),
        file("LiberationSerif-Regular.ttf", "Liberation Serif", FontStyle::Regular),
    ]
}

/// Texts with kerning pairs, accents, a CJK character, emoji (two UTF-16 units) and spaces.
const TEXTS: [&str; 8] = [
    "",
    "A",
    "Hello, World",
    "AVATAR Tomato To.",
    "Crème brûlée à la façon",
    "日本語 text",
    "Smile 😀 and 😀😀 done",
    "The quick brown fox jumps over the lazy dog 0123456789",
];

fn spec(family: &str, size: f64, bold: bool, italic: bool) -> FontSpec {
    FontSpec { family: family.to_owned(), size, bold, italic }
}

/// The width of every prefix, measured on its own, doubled at surrogate pairs.
fn edges_by_definition(db: &FontDb, text: &str, font: &FontSpec) -> Vec<f64> {
    let mut out = vec![0.0];
    // Grow the prefix one character at a time
    // Grow the prefix one character at a time
    let mut prefix = String::new();
    // Quadratic, which is why the real one does not do it
    for c in text.chars() {
        prefix.push(c);
        out.extend(std::iter::repeat_n(db.measure(&prefix, font), c.len_utf16()));
    }
    out
}

/// Every font situation: installed, bold italic, substituted, synthesised, none.
fn situations() -> Vec<(FontDb, FontSpec)> {
    // A database of its own for each
    let db = |files: Vec<FontFile>| {
        let mut db = FontDb::new();
        db.add(&files);
        db
    };
    // Family and style as layout would ask for them
    vec![
        (db(pack()), spec("Liberation Serif", 11.5, false, false)),
        (db(pack()), spec("Carlito", 20.0, true, true)),
        (db(pack()), spec("Calibri", 9.0, false, false)),
        (db(pack().into_iter().take(1).collect()), spec("Carlito", 14.0, true, true)),
        (FontDb::new(), spec("Anything", 12.0, false, false)),
    ]
}

/// Ported: `perf-equivalence.test.ts` case 1.
#[test]
fn fonts_edges_equal_the_width_of_every_prefix() {
    // Exact comparison: one unit in the last place fails
    for (db, font) in situations() {
        for text in TEXTS {
            assert_eq!(db.edges(text, &font), edges_by_definition(&db, text, &font), "{font:?} {text:?}");
        }
    }
}

/// Ported: `perf-equivalence.test.ts` case 2.
#[test]
fn fonts_measure_is_the_last_boundary_of_edges() {
    // The two entry points must agree on the total
    for (db, font) in situations() {
        for text in TEXTS {
            assert_eq!(Some(&db.measure(text, &font)), db.edges(text, &font).last(), "{font:?} {text:?}");
        }
    }
}

/// Ported: `perf-equivalence.test.ts` case 3.
#[test]
fn fonts_added_later_are_seen_whatever_the_spelling() {
    let mut db = FontDb::new();
    let carlito = spec("Carlito", 10.0, false, false);
    // Without fonts the typical widths answer, and the miss is remembered
    let before = db.measure("Hello", &carlito);
    db.add(&pack());
    assert_ne!(db.measure("Hello", &carlito), before);
    // The caller spelling must not change the face
    // The caller spelling must not change the face
    let family = |name: &str| db.resolve(name, false, false).map(|f| f.font.family.clone());
    assert_eq!(family("CARLITO"), family("carlito"));
}
