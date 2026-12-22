//! The number helpers against what V8 answered (`fixtures/oracle/units.json`).
// Helpers outside #[test] functions unwrap too: a failing unwrap is a failing test
#![allow(clippy::unwrap_used)]

use serde_json::Value;
use vd_engine_base::js;

fn rows() -> Vec<Value> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/oracle/units.json");
    serde_json::from_str::<Vec<Value>>(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn check(field: &str, actual: impl Fn(f64) -> String) {
    // Every row is compared, so one run lists all the wrong values
    // A file that lost its rows must not pass
    let rows = rows();
    assert!(rows.len() >= 19);
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|row| {
            let input = row["input"].as_str().unwrap();
            let x: f64 = input.parse().unwrap();
            let expected = row[field].as_str().map_or_else(|| row[field].to_string(), str::to_owned);
            let found = actual(x);
            (expected != found).then(|| format!("{field}({input}): {expected} expected, {found} found"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn round_matches_v8() {
    // The sign of zero is checked apart: both zeros print "0"
    check("round", |x| js::number_to_string(js::round(x)));
    check("roundIsNegativeZero", |x| {
        let r = js::round(x);
        (r == 0.0 && r.is_sign_negative()).to_string()
    });
}

#[test]
fn to_fixed_matches_v8() {
    check("toFixed0", |x| js::to_fixed(x, 0));
    check("toFixed2", |x| js::to_fixed(x, 2));
}

#[test]
fn number_to_string_matches_v8() {
    check("string", js::number_to_string);
}

#[test]
fn to_int32_matches_v8() {
    check("or0", |x| js::to_i32(x).to_string());
}

// Not in the oracle file: the other conversions of the RECIPES table
#[test]
fn typed_array_stores_wrap_or_clamp() {
    assert_eq!((js::to_u8(300.0), js::to_u8(-1.0), js::to_u32(-1.0)), (44, 255, u32::MAX));
    assert_eq!((js::to_u8_clamped(300.0), js::to_u8_clamped(2.5), js::to_u8_clamped(f64::NAN)), (255, 2, 0));
}

#[test]
fn strings_count_utf16_units() {
    // The clef is two UTF-16 units and one Rust char
    let s = "a𝄞b";
    assert_eq!((js::utf16_len(s), js::char_code_at(s, 1), js::char_code_at(s, 9)), (4, Some(0xD834), None));
    assert_eq!(
        (js::slice(s, 1, Some(3)), js::slice(s, -1, None), js::slice(s, 3, Some(1))),
        ("𝄞".into(), "b".into(), String::new())
    );
}

#[test]
fn pow_and_hypot_follow_v8_on_special_values() {
    assert!(js::pow(1.0, f64::INFINITY).is_nan() && js::pow(1.0, f64::NAN).is_nan());
    assert_eq!(js::hypot(f64::NAN, f64::INFINITY), f64::INFINITY);
}

// Not in the oracle file: each value was answered by V8 24 (`String(n)`)
#[test]
fn number_to_string_breaks_a_tie_to_even_as_v8() {
    // The exact value is ...287.25, equally close to ...287.2 and ...287.3
    assert_eq!(js::number_to_string(671_931_088_749_287.2), "671931088749287.2");
}
