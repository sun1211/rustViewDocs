//! The image compares and the oracle JSON compare.
// Helpers outside #[test] functions unwrap too: a failing unwrap is a failing test
#![allow(clippy::unwrap_used)]

use serde_json::json;
use vd_contracts::Bitmap;
use vd_test_support::images::{D5_LEVELS, compare_images, read_png, write_png};
use vd_test_support::oracle::differences;

fn blank(width: u32, height: u32) -> Bitmap {
    Bitmap { width, height, rgba: vec![255; (width * height * 4) as usize].into() }
}

/// `a` with the first channel of its first `count` pixels lowered by `by`.
fn changed(a: &Bitmap, count: usize, by: u8) -> Bitmap {
    // Only the red channel changes, so one pixel counts once
    let mut rgba = a.rgba.to_vec();
    for pixel in rgba.chunks_mut(4).take(count) {
        pixel[0] -= by;
    }
    Bitmap { width: a.width, height: a.height, rgba: rgba.into() }
}

// [F-CORE-16] ported from `$SRC` packages/core/test/testing/contracts.test.ts
#[test]
fn counts_differing_pixels_with_a_tolerance() {
    // One changed channel is one differing pixel unless the tolerance absorbs it
    let a = blank(2, 2);
    let b = changed(&a, 1, 255);
    assert_eq!(compare_images(&a, &b, 16).different_pixels, 1);
    assert_eq!(compare_images(&a, &b, 255).different_pixels, 0);
    assert!(!compare_images(&a, &blank(3, 2), 16).same_size);
}

#[test]
fn exactly_a_tenth_of_a_percent_passes() {
    // 100 of 100,000 pixels
    let a = blank(1000, 100);
    let diff = compare_images(&a, &changed(&a, 100, 3), D5_LEVELS);
    assert_eq!(diff.different_pixels, 100);
    assert!(diff.within_d5(), "{diff}");
}

#[test]
fn one_pixel_more_fails() {
    // 101 of 100,000 pixels
    let a = blank(1000, 100);
    let diff = compare_images(&a, &changed(&a, 101, 3), D5_LEVELS);
    assert_eq!(diff.different_pixels, 101);
    assert!(!diff.within_d5(), "{diff}");
}

#[test]
fn two_levels_are_not_a_difference() {
    let a = blank(10, 10);
    assert_eq!(compare_images(&a, &changed(&a, 100, 2), D5_LEVELS).different_pixels, 0);
    assert_eq!(compare_images(&a, &changed(&a, 100, 3), D5_LEVELS).different_pixels, 100);
}

#[test]
fn reports_the_percentage_and_the_worst_pixel() {
    // Pixel 5 of a 4-wide image is at (1, 1); one of eight pixels is 12.5 %
    let a = blank(4, 2);
    let mut rgba = a.rgba.to_vec();
    rgba[5 * 4 + 1] = 0;
    let diff = compare_images(&a, &Bitmap { width: 4, height: 2, rgba: rgba.into() }, D5_LEVELS);
    assert_eq!((diff.percent(), diff.max_channel_delta, diff.worst), (12.5, 255, Some((1, 1))));
}

#[test]
fn a_different_size_fails_even_when_empty() {
    assert!(!compare_images(&blank(2, 2), &blank(2, 3), D5_LEVELS).within_d5());
}

#[test]
fn a_png_written_is_the_png_read() {
    // A round trip through a real file in the temporary folder
    let a = changed(&blank(3, 2), 2, 7);
    let path = std::env::temp_dir().join(format!("vd-png-{}.png", std::process::id()));
    write_png(&path, &a).unwrap();
    let back = read_png(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(back, a);
}

#[test]
fn numbers_are_equal_within_a_millionth() {
    assert!(differences(&json!({"a": [1.0]}), &json!({"a": [1.000_000_5]})).is_empty());
    assert_eq!(differences(&json!({"a": [1.0]}), &json!({"a": [1.000_002]})).len(), 1);
}

#[test]
fn strings_counts_and_keys_must_match() {
    let expected = json!({"text": "a", "list": [1, 2], "gone": 1});
    let actual = json!({"text": "b", "list": [1], "extra": 1});
    assert_eq!(differences(&expected, &actual).len(), 4);
}
