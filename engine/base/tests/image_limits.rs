//! P1-04: limits, damaged files and the v1.0 image tests (`jpeg-reduced` 1-5, `jpeg-differential` 5, `metafile` 1,
//! `photo-fixtures` 2, 3, 6). Inputs come from `data/images.jsonl`, which `$SRC` made.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

mod common;

use common::{cases, field_bytes};
use vd_engine_base::image::{
    JpegScale, MAX_IMAGE_PIXELS, MetaItem, decode_image, image_size, parse_metafile, reduction_for, reduction_of,
};

const SCALES: [JpegScale; 4] = [JpegScale::Full, JpegScale::Half, JpegScale::Quarter, JpegScale::Eighth];

fn named(name: &str) -> Vec<u8> {
    // One case of the sample by its name
    let case = cases().into_iter().find(|c| c["name"] == name).unwrap();
    field_bytes(&case, "bytes")
}

/// The committed real JPEGs.
fn real() -> Vec<(String, Vec<u8>)> {
    // The mutations carry a file name too, so they are left out
    let found: Vec<(String, Vec<u8>)> = cases()
        .iter()
        .filter_map(|c| {
            let name = c["name"].as_str()?;
            (c["kind"] == "jpeg" && name.ends_with(".jpg") && !name.starts_with("mutation"))
                .then(|| (name.to_owned(), field_bytes(c, "bytes")))
        })
        .collect();
    // Progressive, restarts, 4:2:2, grey and Apple's encoder
    assert!(found.len() >= 9, "{}", found.len());
    found
}

/// `$SRC`'s box reduction: each pixel the mean of the source pixels of its block that are inside the picture.
fn box_reduced(rgba: &[u8], w: usize, h: usize, d: usize) -> Vec<u8> {
    // A block cut by the edge averages what it has
    let (ow, oh) = (w.div_ceil(d), h.div_ceil(d));
    let mut out = vec![255u8; ow * oh * 4];
    // Three colour channels of every output pixel
    for y in 0..oh {
        for x in 0..ow {
            for k in 0..3 {
                let block: Vec<u32> = (y * d..h.min(y * d + d))
                    .flat_map(|sy| (x * d..w.min(x * d + d)).map(move |sx| u32::from(rgba[(sy * w + sx) * 4 + k])))
                    .collect();
                let n = block.len() as u32;
                out[(y * ow + x) * 4 + k] = ((block.iter().sum::<u32>() + n / 2) / n) as u8;
            }
        }
    }
    out
}

#[test]
fn image_reduced_jpeg_is_within_tolerance_of_the_box_reduced_full_decode() {
    // The last reduced row and column are left out: the transform sees the whole block there
    // Every file at 1/2, 1/4 and 1/8
    // `jpeg-reduced` 2: size is ceil(size / d), and whole blocks inside differ by at most 8, on average by 1
    let mut inputs = real();
    inputs.push(("photo 444".into(), named("photo 444 restart 0")));
    inputs.push(("photo 420".into(), named("photo 420 restart 0")));
    let mut compared = 0;
    for (name, bytes) in &inputs {
        let full = decode_image(bytes, MAX_IMAGE_PIXELS, JpegScale::Full).unwrap();
        for scale in &SCALES[1..] {
            let d = scale.denominator();
            let got = decode_image(bytes, MAX_IMAGE_PIXELS, *scale).unwrap();
            let (w, h) = (full.width as usize, full.height as usize);
            assert_eq!((got.width as usize, got.height as usize), (w.div_ceil(d), h.div_ceil(d)), "{name} 1/{d}");
            let reference = box_reduced(&full.rgba, w, h, d);
            let (inner_w, inner_h) = ((w / d).saturating_sub(1), (h / d).saturating_sub(1));
            let differences: Vec<u32> = (0..inner_h)
                .flat_map(|y| (0..inner_w).map(move |x| (y * got.width as usize + x) * 4))
                .flat_map(|at| (at..at + 3).map(|i| u32::from(got.rgba[i].abs_diff(reference[i]))))
                .collect();
            // A picture too small to have an interior at this size has nothing to compare
            if differences.is_empty() {
                continue;
            }
            compared += 1;
            let mean = f64::from(differences.iter().sum::<u32>()) / differences.len() as f64;
            assert!(*differences.iter().max().unwrap() <= 8, "{name} 1/{d}");
            assert!(mean <= 1.0, "{name} 1/{d}: mean {mean}");
        }
    }
    assert!(compared >= 20, "only {compared} compared");
}

#[test]
fn image_over_the_pixel_limit_is_refused_at_every_scale_and_format() {
    // One pixel under refuses, the exact size accepts
    // `jpeg-differential` 5 and `jpeg-reduced` 3: the budget counts full-size pixels, whatever the reduction
    let jpeg = named("photo 420 restart 0");
    for scale in SCALES {
        assert!(decode_image(&jpeg, 45 * 37 - 1, scale).is_none());
        assert!(decode_image(&jpeg, 45 * 37, scale).is_some());
    }
    // The first picture of each other format that v1.0 decoded
    let decoded = |prefix: &str| {
        let found =
            cases().into_iter().find(|c| c["name"].as_str().unwrap().starts_with(prefix) && !c["out"].is_null());
        field_bytes(&found.unwrap(), "bytes")
    };
    for name in ["photo png lossless", "gif ", "bmp "] {
        let bytes = decoded(name);
        let picture = decode_image(&bytes, MAX_IMAGE_PIXELS, JpegScale::Full).unwrap();
        let pixels = u64::from(picture.width) * u64::from(picture.height);
        assert!(decode_image(&bytes, pixels - 1, JpegScale::Full).is_none(), "{name}");
    }
}

#[test]
fn image_huge_declared_size_is_refused_before_allocation() {
    // One header of each format
    // Headers that claim 65,535 x 65,535 pixels, or 2^31 - 1 a side, with no pixel data behind them
    let png: Vec<u8> = [
        &b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..],
        &[0x7f, 0xff, 0xff, 0xff, 0x7f, 0xff, 0xff, 0xff],
        &[8, 6, 0, 0, 0],
        &[0; 4],
    ]
    .concat();
    let jpeg: Vec<u8> = vec![0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0xff, 0xff, 0xff, 0xff, 1, 1, 0x11, 0, 0xff, 0xd9];
    let gif: Vec<u8> = [&b"GIF89a"[..], &[0xff, 0xff, 0xff, 0xff, 0, 0, 0], &[0x3b]].concat();
    let mut bmp = vec![0u8; 54];
    bmp[..2].copy_from_slice(b"BM");
    bmp[18..26].copy_from_slice(&[0xff, 0xff, 0xff, 0x7f, 0xff, 0xff, 0xff, 0x7f]);
    bmp[28] = 24;
    // Any allocation of that size would abort the test process
    for bytes in [png, jpeg, gif, bmp] {
        for scale in SCALES {
            assert!(decode_image(&bytes, MAX_IMAGE_PIXELS, scale).is_none(), "{:?}", &bytes[..4]);
        }
    }
}

#[test]
fn image_damaged_jpegs_never_fail_and_reduce_the_same_way() {
    // The first 40 cases are truncations
    // The rest flip bytes past the start markers
    // `jpeg-reduced` 4: cut at many points and bytes flipped: a picture or none, the same answer at every scale
    let good = named("photo 420 restart 3");
    let mut state = 12345u32;
    for n in 0..120usize {
        let bytes: Vec<u8> = if n < 40 {
            good[..good.len() * (n + 1) / 41].to_vec()
        } else {
            good.iter()
                .enumerate()
                .map(|(i, &v)| {
                    state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    if i > 20 && f64::from(state) / 4_294_967_296.0 < 0.002 { v ^ 0xff } else { v }
                })
                .collect()
        };
        let full = decode_image(&bytes, 1_000_000, JpegScale::Full);
        for scale in &SCALES[1..] {
            let reduced = decode_image(&bytes, 1_000_000, *scale);
            assert_eq!(reduced.is_some(), full.is_some(), "case {n}");
            if let (Some(full), Some(reduced)) = (&full, reduced) {
                let d = scale.denominator() as u32;
                assert_eq!((reduced.width, reduced.height), (full.width.div_ceil(d), full.height.div_ceil(d)));
            }
        }
    }
}

#[test]
fn image_truncated_jpeg_scan_still_gives_a_picture_of_the_declared_size() {
    // Cut in the middle of the entropy-coded data
    // Half the scan is missing: the frame header still sets the size, and the missing part is filled, not an error
    let good = named("photo 420 restart 0");
    let scan = good.windows(2).position(|w| w == [0xff, 0xda]).unwrap();
    let cut = &good[..scan + (good.len() - scan) / 2];
    let picture = decode_image(cut, MAX_IMAGE_PIXELS, JpegScale::Full).unwrap();
    assert_eq!((picture.width, picture.height), (45, 37));
    let whole = decode_image(&good, MAX_IMAGE_PIXELS, JpegScale::Full).unwrap();
    assert_eq!(picture.rgba[..45 * 4], whole.rgba[..45 * 4], "the first row arrived before the cut");
    assert_ne!(picture.rgba, whole.rgba);
}

#[test]
fn image_png_with_a_wrong_checksum_is_still_drawn() {
    // The last byte of the header chunk's CRC is flipped
    // `$SRC` does not verify chunk CRCs: a damaged file shows what it can
    let good = named("photo png lossless");
    let mut bad = good.clone();
    let end = 8 + 12 + 13;
    bad[end - 1] ^= 1;
    let got = decode_image(&bad, MAX_IMAGE_PIXELS, JpegScale::Full);
    assert_eq!(got, decode_image(&good, MAX_IMAGE_PIXELS, JpegScale::Full));
    assert!(got.is_some());
}

#[test]
fn image_formats_other_than_jpeg_ignore_the_reduction() {
    // `jpeg-reduced` 5
    let png = named("photo png lossless");
    assert_eq!(decode_image(&png, MAX_IMAGE_PIXELS, JpegScale::Eighth).unwrap().width, 37);
    assert_eq!(reduction_for(&png, 1.0, 1.0, [0.0; 4]), JpegScale::Full);
}

#[test]
fn image_reduction_is_the_largest_divisor_of_the_block_from_eight_up() {
    // 8 divides 8 and 16, not 9, 11 or 17
    // The table of v1.0: source pixels per device pixel and the denominator
    let table = [
        (1.0, 1),
        (1.99, 1),
        (2.0, 1),
        (4.0, 1),
        (7.99, 1),
        (8.0, 8),
        (8.99, 8),
        (9.0, 1),
        (10.0, 2),
        (12.0, 4),
        (14.0, 2),
        (16.0, 8),
        (17.0, 1),
        (24.0, 8),
        (50.0, 2),
    ];
    for (f, d) in table {
        assert_eq!(reduction_of(f, f).denominator(), d, "{f}");
    }
    // Both axes must allow it
    for ((x, y), d) in [((8.0, 3.0), 1), ((8.0, 16.0), 8), ((12.0, 20.0), 4), ((4.0, 16.0), 1)] {
        assert_eq!(reduction_of(x, y).denominator(), d, "{x} x {y}");
    }
}

#[test]
fn image_gif_dictionary_entry_takes_the_first_pixel_of_the_run() {
    // A 16 x 1 GIF built by hand from the format: codes clear, 0 1 2 3, 6 8, 7, 1 1 1, end. `$SRC` draws
    // 0 1 2 3 0 1 2 3 0 1 3 3 1 1 1 1 here; ffmpeg draws what is asserted
    let bytes = hex("47494638396110000100810000000000505050a0a0a0f0f0f02c00000000100001000002064434863ae151003b");
    let picture = decode_image(&bytes, MAX_IMAGE_PIXELS, JpegScale::Full).unwrap();
    let got: Vec<u8> = picture.rgba.chunks(4).map(|p| p[0] / 80).collect();
    assert_eq!(got, [0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 1, 1, 1, 1]);
}

fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.chars().filter_map(|c| c.to_digit(16)).map(|d| d as u8).collect();
    // Two digits a byte
    digits.chunks(2).map(|pair| pair[0] * 16 + pair[1]).collect()
}

#[test]
fn image_emf_records_become_paths_a_bitmap_and_text() {
    // Two paths, a bitmap, then the text run, in record order
    // `metafile` 1 [F-WORD-32]: a 100 mm frame is 283.46 pt
    let emf = named("sample emf");
    let picture = parse_metafile(&emf).unwrap();
    assert!((picture.width - 283.46).abs() < 0.05, "{}", picture.width);
    let kinds: Vec<&str> = picture
        .items
        .iter()
        .map(|item| match item {
            MetaItem::Path { .. } => "path",
            MetaItem::Bitmap { .. } => "bitmap",
            MetaItem::Text(run) => {
                assert_eq!(run.text, "Hi");
                "text"
            }
        })
        .collect();
    assert_eq!(kinds, ["path", "path", "bitmap", "text"]);
    // Not a metafile, or truncated: no picture and no panic
    assert!(parse_metafile(&[0; 40]).is_none());
    assert!(parse_metafile(&emf[..90]).is_none());
}

#[test]
fn image_every_committed_real_jpeg_is_sized_and_decodes_at_every_scale() {
    // The sizer and the decoder must agree
    // `photo-fixtures` 6 (the README of checksums belongs to `$SRC`'s fixtures)
    for (name, bytes) in real() {
        let (w, h) = image_size(&bytes).unwrap();
        for scale in SCALES {
            let picture = decode_image(&bytes, MAX_IMAGE_PIXELS, scale).unwrap();
            let d = scale.denominator() as u32;
            assert_eq!((picture.width, picture.height), (w.div_ceil(d), h.div_ceil(d)), "{name}");
        }
    }
}

#[test]
fn image_photo_png_decodes_to_exactly_its_pixels_and_jpegs_stay_close() {
    // Alpha is left out: JPEG has none
    // The mean is over three channels of every pixel
    // `photo-fixtures` 2 and 3: PNG is lossless; 4:4:4 JPEG stays within a mean of 6, 4:2:0 within 14
    let mut checked = 0;
    for case in cases().iter().filter(|c| c.get("input").is_some()) {
        let name = case["name"].as_str().unwrap();
        let source = field_bytes(case, "input");
        let picture = decode_image(&field_bytes(case, "bytes"), MAX_IMAGE_PIXELS, JpegScale::Full).unwrap();
        assert_eq!(picture.rgba.len(), source.len(), "{name}");
        let differences = picture
            .rgba
            .chunks(4)
            .zip(source.chunks(4))
            .flat_map(|(a, b)| (0..3).map(|k| u32::from(a[k].abs_diff(b[k]))));
        let mean = f64::from(differences.sum::<u32>()) / (source.len() as f64 * 0.75);
        let limit = match () {
            () if name.starts_with("photo png") => 0.0,
            () if name.contains("420") => 14.0,
            () => 6.0,
        };
        assert!(mean <= limit, "{name}: {mean}");
        checked += 1;
    }
    assert_eq!(checked, 7);
}
