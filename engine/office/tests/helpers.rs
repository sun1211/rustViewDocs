//! The small text helpers against what `$SRC` answered (`data/generate-units.ts`).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use serde_json::Value;
use vd_engine_office::formats::decode_text::decode_text;
use vd_engine_office::formats::odf_units::odf_length;
use vd_engine_office::word::hyphenate::Hyphenator;
use vd_engine_office::word::numfmt::format_num;
use vd_engine_office::word::symbol_fonts::{map_symbol_text, symbol_char};

fn cases(key: &str) -> Vec<Value> {
    let all: Value = serde_json::from_str(include_str!("data/units.json")).unwrap();
    let found = all[key].as_array().unwrap().clone();
    // An empty list would pass every comparison
    assert!(!found.is_empty(), "{key}");
    found
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap()
}

#[test]
fn helpers_number_formats_match_v1() {
    for c in cases("nums") {
        assert_eq!(format_num(c[0].as_i64().unwrap(), text(&c[1])), text(&c[2]), "{c}");
    }
}

#[test]
fn helpers_symbol_fonts_match_v1() {
    // The codes the generator asked for, in its order
    let codes: Vec<u32> = (0..0x120).chain(0xf000..0xf110).chain([0x2022, 0x1f600]).collect();
    for c in cases("symbols") {
        let expected = c[1].as_array().unwrap();
        assert_eq!(expected.len(), codes.len());
        for (&code, want) in codes.iter().zip(expected) {
            let found = symbol_char(text(&c[0]), code).map(String::from);
            assert_eq!(found.as_deref(), want.as_str(), "{} {code:#x}", c[0]);
        }
    }
    // Whole runs, unmapped characters kept
    for c in cases("mapped") {
        assert_eq!(map_symbol_text(text(&c[0]), text(&c[1])), text(&c[2]), "{c}");
    }
}

#[test]
fn helpers_text_decoding_matches_v1() {
    // Byte-order marks, invalid UTF-8, lone surrogates and odd lengths
    for c in cases("decoded") {
        let bytes: Vec<u8> =
            c[0].as_array().unwrap().iter().map(|b| u8::try_from(b.as_u64().unwrap()).unwrap()).collect();
        assert_eq!(decode_text(&bytes), text(&c[1]), "{bytes:02x?}");
    }
}

#[test]
fn helpers_odf_lengths_match_v1() {
    // Units, bad input and the em base
    for c in cases("odf") {
        let found = odf_length(text(&c[0]), c[1].as_f64().unwrap());
        // Both none, or both the same length
        match (found, c[2].as_f64()) {
            (Some(a), Some(b)) => assert!((a - b).abs() <= 1e-9, "{c}: {a}"),
            (a, b) => assert_eq!(a, b, "{c}"),
        }
    }
}

#[test]
fn helpers_hyphenation_points_match_v1() {
    // One instance, so pattern sets are reused as in a document
    let hyphenator = Hyphenator::default();
    for c in cases("points") {
        let expected: Vec<usize> =
            c[2].as_array().unwrap().iter().map(|p| usize::try_from(p.as_u64().unwrap()).unwrap()).collect();
        assert_eq!(hyphenator.points(text(&c[0]), c[1].as_str()), expected, "{c}");
    }
}
