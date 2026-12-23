//! Image XObjects and inline images (ISO 32000-2 §8.9): sample unpacking at 1–16 bits, /Decode, colour spaces,
//! stencil masks, colour-key masks, explicit /Mask streams and /SMask soft masks; DCT through the engine's JPEG
//! decoder. JPEG 2000 and JBIG2 are not decoded (the image is skipped with a warning). Pixel counts are checked
//! before allocating.
// Ported: $SRC packages/engine-ts/src/pdf/image.ts
// Engine: hayro-interpret x_object.rs (image decoding, MAX_DECODED_IMAGE_BYTES 64 MiB), hayro-syntax filter/{dct,ccitt}.rs

use std::collections::HashMap;

use vd_contracts::{EngineError, WarningCode};
use vd_engine_base::image::{JpegScale, decode_image};
use vd_engine_base::js;

use crate::ccitt::{CcittParams, decode_ccitt};
use crate::colorspace::{ColorSpace, SpaceKind, parse_color_space};
use crate::display::{PdfImage, Rgb};
use crate::document::PdfDocument;
use crate::filters::{ImageCodec, ImageFilter, filter_chain};
use crate::objects::{PdfDict, PdfObj, PdfStream, entry};

/// Masks nest at most this deep.
const MAX_MASK_DEPTH: u32 = 2;
/// Largest packed sample buffer, and largest picture after a mask upsamples it.
const MAX_SAMPLE_BYTES: u64 = 1 << 30;
const MAX_MASKED_PIXELS: u64 = 64 * 1024 * 1024;

/// Expands the abbreviated keys of an inline-image dictionary.
#[must_use]
pub fn expand_inline_dict(d: PdfDict) -> PdfDict {
    // Keys keep their order
    d.into_iter()
        .map(|(k, v)| {
            // The abbreviations of ISO 32000-2 Table 91
            let full = match k.as_str() {
                "BPC" => "BitsPerComponent",
                "CS" => "ColorSpace",
                "D" => "Decode",
                "DP" => "DecodeParms",
                "F" => "Filter",
                "H" => "Height",
                "IM" => "ImageMask",
                "I" => "Interpolate",
                "W" => "Width",
                "L" => "Length",
                // Every other key passes as it is
                _ => return (k, v),
            };
            (full.to_owned(), v)
        })
        .collect()
}

/// Sample `i` of `bpc` bits in a row starting at byte `row`; short data reads as zeros.
fn sample_at(data: &[u8], row: usize, i: usize, bpc: u32) -> u32 {
    let byte = |at: usize| u32::from(data.get(row.saturating_add(at)).copied().unwrap_or(0));
    // Samples are read most significant bit first
    // Depths are 1, 2, 4, 8 and 16; the last arm is 4
    match bpc {
        8 => byte(i),
        16 => (byte(i.saturating_mul(2)) << 8) | byte(i.saturating_mul(2).saturating_add(1)),
        1 => (byte(i >> 3) >> (7_usize.saturating_sub(i & 7))) & 1,
        2 => (byte(i >> 2) >> (6_usize.saturating_sub((i & 3) << 1))) & 3,
        _ => (byte(i >> 1) >> (4_usize.saturating_sub((i & 1) << 2))) & 15,
    }
}

/// The raw samples of an image plus how to read them.
struct Samples<'a> {
    data: &'a [u8],
    width: usize,
    height: usize,
    bpc: u32,
    n: usize,
    row_bytes: usize,
}

/// Whether an image stream can be decoded at a reduced size: a JPEG with no mask of its own.
///
/// # Errors
/// A typed error from resolving the filter entry.
pub fn is_reducible_jpeg(doc: &PdfDocument, dict: &PdfDict) -> Result<bool, EngineError> {
    // The DCT codec ends a filter chain; masks make the reduction unsafe
    let dct = filter_chain(dict, &|o| doc.resolve(o))?.iter().any(|f| f.name == "DCTDecode");
    Ok(dct && !dict.contains_key("SMask") && !dict.contains_key("Mask"))
}

/// Column and row of pixel `i` in rows of `width`.
fn position(i: usize, width: usize) -> (usize, usize) {
    let width = width.max(1);
    (i.checked_rem(width).unwrap_or(0), i.checked_div(width).unwrap_or(0))
}

/// An RGBA picture of `width` x `height`.
fn picture(width: usize, height: usize, stencil: bool, rgba: Vec<u8>) -> PdfImage {
    PdfImage { width: width as u32, height: height as u32, stencil, rgba: rgba.into() }
}

/// Decodes an image XObject (or an inline image given as a stream with expanded keys) to RGBA, or `None` when it cannot
/// be drawn. A reducible JPEG is decoded at `scale` of its size; any other image ignores it.
///
/// # Errors
/// A typed error from loading the objects of the image.
pub fn decode_pdf_image(
    doc: &PdfDocument,
    stream: &PdfStream,
    resources: Option<&PdfDict>,
    scale: JpegScale,
) -> Result<Option<PdfImage>, EngineError> {
    decode_at(doc, stream, resources, 0, scale)
}

fn decode_at(
    doc: &PdfDocument,
    stream: &PdfStream,
    resources: Option<&PdfDict>,
    depth: u32,
    scale: JpegScale,
) -> Result<Option<PdfImage>, EngineError> {
    let d = &*stream.dict;
    let width = doc.num(d, "Width")?.unwrap_or(0.0).trunc();
    let height = doc.num(d, "Height")?.unwrap_or(0.0).trunc();
    // Dimensions come from the file: nonsense and over-large images are refused before anything is allocated
    let max = doc.limits().max_image_pixels as f64;
    if !(width > 0.0 && height > 0.0) || width * height > max {
        if width * height > max {
            doc.warn(WarningCode::ImageSkipped);
        }
        return Ok(None);
    }
    let (width, height) = (width as usize, height as usize);
    // An image mask is a 1-bit stencil painted with the fill colour, not a colour image
    // Sizes are safe from here on
    let is_mask = matches!(doc.resolve(entry(d, "ImageMask"))?, PdfObj::Bool(true));
    // A stream that decodes past the limit is skipped, not fatal
    let decoded = match doc.decode(stream) {
        Ok(decoded) => decoded,
        Err(EngineError::Limit { .. }) => {
            doc.warn(WarningCode::ImageSkipped);
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    // A mask needs no colour space
    let mut bpc = if is_mask { 1.0 } else { doc.num(d, "BitsPerComponent")?.unwrap_or(8.0).trunc() };
    let cs = if is_mask { None } else { parse_color_space(doc, entry(d, "ColorSpace"), resources)? };
    let mut data = decoded.data;
    // Image codecs: DCT yields finished pixels; CCITT yields 1-bit rows; JPX and JBIG2 are not decoded
    match decoded.image {
        None => {}
        Some(ImageCodec { filter: ImageFilter::Dct, .. }) => {
            let scale = if is_reducible_jpeg(doc, d)? { scale } else { JpegScale::Full };
            // Only JPEG data counts: the decoder would also read other picture formats
            let jpeg = data.starts_with(&[0xff, 0xd8]);
            let Some(img) = jpeg.then(|| decode_image(&data, doc.limits().max_image_pixels, scale)).flatten() else {
                doc.warn(WarningCode::ImageSkipped);
                return Ok(None);
            };
            let img = PdfImage { width: img.width, height: img.height, stencil: false, rgba: img.rgba };
            return apply_masks(doc, d, resources, img, depth, None).map(Some);
        }
        Some(ImageCodec { filter: ImageFilter::CcittFax, parms }) => {
            let Some(rows) = ccitt_rows(doc, &data, parms.as_deref(), height)? else {
                doc.warn(WarningCode::ImageSkipped);
                return Ok(None);
            };
            data = rows;
            bpc = 1.0;
        }
        Some(_) => {
            doc.warn(WarningCode::ImageSkipped);
            return Ok(None);
        }
    }
    if ![1.0, 2.0, 4.0, 8.0, 16.0].contains(&bpc) {
        return Ok(None);
    }
    let bpc = bpc as u32;
    if is_mask {
        let samples = Samples { data: &data, width, height, bpc: 1, n: 1, row_bytes: width.div_ceil(8) };
        return stencil_image(doc, d, &samples).map(Some);
    }
    // A colour image needs a usable (non-pattern) colour space
    let Some(cs) = cs.filter(|cs| cs.n >= 1 && !cs.is_pattern()) else { return Ok(None) };
    let row_bytes = (width as u64).saturating_mul(cs.n as u64).saturating_mul(u64::from(bpc)).div_ceil(8);
    if row_bytes.saturating_mul(height as u64) > MAX_SAMPLE_BYTES {
        return Ok(None);
    }
    let samples = Samples { data: &data, width, height, bpc, n: cs.n, row_bytes: row_bytes as usize };
    let base = convert_samples(doc, d, &cs, &samples)?;
    apply_masks(doc, d, resources, base, depth, Some(&samples)).map(Some)
}

/// The packed rows of a CCITT fax picture.
fn ccitt_rows(
    doc: &PdfDocument,
    data: &[u8],
    parms: Option<&PdfDict>,
    height: usize,
) -> Result<Option<Vec<u8>>, EngineError> {
    // Absent parameters take the fax defaults
    let number = |key: &str, other: f64| -> Result<f64, EngineError> {
        Ok(parms.map(|p| doc.num(p, key)).transpose()?.flatten().unwrap_or(other).trunc())
    };
    // Only the boolean true sets a flag
    let flag = |key: &str| -> Result<bool, EngineError> {
        Ok(matches!(parms.map(|p| doc.resolve(entry(p, key))).transpose()?, Some(PdfObj::Bool(true))))
    };
    let params = CcittParams {
        k: number("K", 0.0)?,
        columns: number("Columns", 1728.0)?,
        rows: number("Rows", height as f64)?,
        black_is_1: flag("BlackIs1")?,
        byte_align: flag("EncodedByteAlign")?,
    };
    Ok(decode_ccitt(data, &params, height as f64))
}

/// A stencil: alpha is the painted coverage (sample 0 paints unless /Decode is [1 0]).
fn stencil_image(doc: &PdfDocument, d: &PdfDict, s: &Samples) -> Result<PdfImage, EngineError> {
    let decode = doc.array(d, "Decode")?;
    // Default Decode [0 1] paints 0 bits; [1 0] paints 1 bits
    let invert = decode.and_then(|a| a.first().and_then(PdfObj::number)) == Some(1.0);
    let mut rgba = vec![0; s.width.saturating_mul(s.height).saturating_mul(4)];
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = position(i, s.width);
        let bit = sample_at(s.data, y.saturating_mul(s.row_bytes), x, 1);
        // The stencil's coverage goes in alpha; colour comes from the fill at paint time
        pixel[3] = if (bit == 0) != invert { 255 } else { 0 };
    }
    Ok(picture(s.width, s.height, true, rgba))
}

/// Converts raw samples to RGBA through the colour space and the /Decode array.
fn convert_samples(doc: &PdfDocument, d: &PdfDict, cs: &ColorSpace, s: &Samples) -> Result<PdfImage, EngineError> {
    let (width, bpc, n) = (s.width.max(1), s.bpc, s.n);
    let mut rgba = vec![0; s.width.saturating_mul(s.height).saturating_mul(4)];
    let max = js::pow(2.0, f64::from(bpc)) - 1.0;
    let given: Option<Vec<f64>> =
        doc.array(d, "Decode")?.map(|a| a.iter().take(64).map(|x| x.number().unwrap_or(0.0)).collect());
    let default = cs.decode_default(bpc);
    let at = |i: usize| given.as_ref().and_then(|g| g.get(i)).copied();
    let decode: Vec<(f64, f64)> = default
        .iter()
        .enumerate()
        .map(|(i, &(lo, hi))| {
            (at(i.saturating_mul(2)).unwrap_or(lo), at(i.saturating_mul(2).saturating_add(1)).unwrap_or(hi))
        })
        .collect();
    // Whether /Decode differs from the default (then the fast path cannot be used)
    let custom = decode != default;
    // A raw sample mapped into its /Decode range
    let value = |v: u32, c: usize| {
        let (lo, hi) = decode.get(c).copied().unwrap_or((0.0, 1.0));
        lo + (f64::from(v) / max) * (hi - lo)
    };
    // One-component spaces (gray, indexed, separation) are memoised per sample value
    let mut memo: HashMap<u32, Rgb> = HashMap::new();
    let mut comps = vec![0.0; n];
    // Fast path: 8-bit gray or RGB with the default decode copies bytes directly
    let fast = !custom && bpc == 8 && matches!(cs.kind, SpaceKind::Gray | SpaceKind::Rgb);
    // One output pixel per sample position
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = position(i, width);
        let row = y.saturating_mul(s.row_bytes);
        let byte = |at: usize| s.data.get(row.saturating_add(at)).copied().unwrap_or(0);
        let [r, g, b] = if fast && n == 1 {
            [byte(x); 3]
        } else if fast {
            let p = x.saturating_mul(3);
            [byte(p), byte(p.saturating_add(1)), byte(p.saturating_add(2))]
        } else if n == 1 {
            let v = sample_at(s.data, row, x, bpc);
            *memo.entry(v).or_insert_with(|| cs.to_rgb(&[value(v, 0)]))
        } else {
            // Multi-component: decode each sample into the space's range, then convert
            for (c, comp) in comps.iter_mut().enumerate() {
                *comp = value(sample_at(s.data, row, x.saturating_mul(n).saturating_add(c), bpc), c);
            }
            cs.to_rgb(&comps)
        };
        *pixel = [r, g, b, 255];
    }
    Ok(picture(s.width, s.height, false, rgba))
}

/// A mask stream with the entries that make it what a mask must be.
fn as_mask(s: &PdfStream, soft: bool) -> PdfStream {
    let mut dict: PdfDict = (*s.dict).clone();
    // Soft masks are DeviceGray by definition; an explicit /Mask is always an image mask
    if soft {
        dict.insert("ColorSpace".into(), PdfObj::Name("DeviceGray".into()));
        dict.shift_remove("ImageMask");
    } else {
        dict.insert("ImageMask".into(), PdfObj::Bool(true));
    }
    // The stream bytes are shared, only the dictionary changes
    PdfStream::new(dict, s.raw.clone(), s.num, s.gen_num)
}

/// Applies /SMask, or else /Mask (stencil stream or colour key), to a converted image.
fn apply_masks(
    doc: &PdfDocument,
    d: &PdfDict,
    resources: Option<&PdfDict>,
    img: PdfImage,
    depth: u32,
    samples: Option<&Samples>,
) -> Result<PdfImage, EngineError> {
    if depth > MAX_MASK_DEPTH {
        return Ok(img);
    }
    // A soft mask (a gray image) gives per-pixel alpha and wins over /Mask
    let smask = doc.resolve(entry(d, "SMask"))?;
    let mask = doc.resolve(entry(d, "Mask"))?;
    // Either entry may hold the mask stream
    let stream = match (&smask, &mask) {
        (PdfObj::Stream(s), _) => Some((s, true)),
        (_, PdfObj::Stream(s)) => Some((s, false)),
        _ => None,
    };
    // A mask that cannot be decoded leaves the image as it is
    if let Some((s, soft)) = stream {
        let m = decode_at(doc, &as_mask(s, soft), resources, depth.saturating_add(1), JpegScale::Full)?;
        return Ok(match m {
            Some(m) => with_alpha(img, &m, soft),
            None => img,
        });
    }
    // Colour-key masking compares raw samples with [min max] pairs per component
    let (Some(items), Some(s)) = (mask.as_array(), samples) else { return Ok(img) };
    let mut ranges = Vec::new();
    for x in items.iter().take(s.n.saturating_mul(2)) {
        ranges.push(doc.resolve(x)?.number().unwrap_or(0.0));
    }
    if ranges.len() < s.n.saturating_mul(2) {
        return Ok(img);
    }
    // The pixels are changed on a copy
    let mut out = img.rgba.to_vec();
    for (i, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = position(i, s.width);
        let row = y.saturating_mul(s.row_bytes);
        let keyed = ranges.as_chunks::<2>().0.iter().enumerate().all(|(c, &[low, high])| {
            let v = f64::from(sample_at(s.data, row, x.saturating_mul(s.n).saturating_add(c), s.bpc));
            v >= low && v <= high
        });
        if keyed {
            pixel[3] = 0;
        }
    }
    Ok(PdfImage { rgba: out.into(), ..img })
}

/// The image with alpha taken from `m`; the finer of the two sizes wins, sampled by nearest neighbour.
fn with_alpha(img: PdfImage, m: &PdfImage, soft: bool) -> PdfImage {
    // When the mask is finer than the image, the image is upsampled so no mask detail is lost
    let w = u64::from(img.width.max(m.width));
    let h = u64::from(img.height.max(m.height));
    if w.saturating_mul(h) > MAX_MASKED_PIXELS {
        return img;
    }
    // The pixel of a picture that a position of the output falls on
    let pixel = |p: &PdfImage, x: u64, y: u64| {
        let ix = (x.saturating_mul(u64::from(p.width)).checked_div(w).unwrap_or(0))
            .min(u64::from(p.width.saturating_sub(1)));
        let iy = (y.saturating_mul(u64::from(p.height)).checked_div(h).unwrap_or(0))
            .min(u64::from(p.height.saturating_sub(1)));
        let at = iy.saturating_mul(u64::from(p.width)).saturating_add(ix).saturating_mul(4) as usize;
        p.rgba.get(at..at.saturating_add(4)).and_then(|s| s.first_chunk::<4>().copied()).unwrap_or_default()
    };
    let mut out = vec![0; w.saturating_mul(h).saturating_mul(4) as usize];
    for (i, to) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = position(i, usize::try_from(w).unwrap_or(usize::MAX));
        let (x, y) = (x as u64, y as u64);
        let [r, g, b, a] = pixel(&img, x, y);
        let [mr, _, _, ma] = pixel(m, x, y);
        // A gray soft mask's value is the opacity; a stencil paints where its own alpha says so
        let cover = if soft { mr } else { ma };
        *to = [r, g, b, js::to_u8(js::round(f64::from(cover) * f64::from(a) / 255.0))];
    }
    picture(w as usize, h as usize, false, out)
}
