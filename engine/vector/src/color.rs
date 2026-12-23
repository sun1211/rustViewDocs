//! Colour conversion for vector art: CMYK, Gray as ink and Lab to display sRGB with the reference's profile-free
//! formulas, hex parsing for effect parameters, and the `OKLab` mix of Perceptual gradients.
// Ported: $SRC packages/engine-ts/src/vector/color.ts
// Engine: $VECTORCRAFT color Color::to_rgb_uncalibrated, cms, libraries::{oklab_to_srgb, srgb_to_oklab}

use vd_engine_base::js;

/// Display colour, components 0..1.
pub type Rgb01 = [f64; 3];

/// Clamps to 0..1 (NaN and infinities become 0).
fn clamp01(v: f64) -> f64 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
}

/// CMYK (0..1 each) to sRGB with the naive formula `(1 − c)(1 − k)`.
#[must_use]
pub fn cmyk_to_rgb(c: f64, m: f64, y: f64, k: f64) -> Rgb01 {
    // Each channel is what the ink leaves, scaled by what black leaves
    let kk = 1.0 - clamp01(k);
    [(1.0 - clamp01(c)) * kk, (1.0 - clamp01(m)) * kk, (1.0 - clamp01(y)) * kk]
}

/// Gray as ink (0 white, 1 black) to sRGB.
#[must_use]
pub fn gray_to_rgb(k: f64) -> Rgb01 {
    let v = 1.0 - clamp01(k);
    [v, v, v]
}

/// The sRGB transfer function (linear light to encoded).
fn encode(v: f64) -> f64 {
    if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * js::pow(v, 1.0 / 2.4) - 0.055 }
}

/// The encoded value back to linear light.
fn decode(v: f64) -> f64 {
    if v <= 0.040_45 { v / 12.92 } else { js::pow((v + 0.055) / 1.055, 2.4) }
}

/// CIE L*a*b* (D50) to sRGB: Lab to XYZ, Bradford adaptation to D65, linear sRGB, gamma encoding.
#[must_use]
pub fn lab_to_rgb(l: f64, a: f64, b: f64) -> Rgb01 {
    // 1. Lab to XYZ relative to the D50 white
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let inv = |t: f64| {
        if t * t * t > 216.0 / 24389.0 { t * t * t } else { (116.0 * t - 16.0) / (24389.0 / 27.0) }
    };
    let x = 0.9642 * inv(fx);
    let y = if l > 8.0 { js::pow((l + 16.0) / 116.0, 3.0) } else { l / (24389.0 / 27.0) };
    let z = 0.8249 * inv(fz);
    // 2. XYZ (D50) to linear sRGB through the Bradford-adapted matrix
    let r = 3.133_856_1 * x - 1.616_866_7 * y - 0.490_614_6 * z;
    let g = -0.978_768_4 * x + 1.916_141_5 * y + 0.033_454_0 * z;
    let bl = 0.071_945_3 * x - 0.228_991_4 * y + 1.405_242_7 * z;
    // 3. Gamma encoding, clipped to the sRGB gamut
    [clamp01(encode(r)), clamp01(encode(g)), clamp01(encode(bl))]
}

/// Parses `#rgb` or `#rrggbb` (any case, the hash optional); `None` when it is not a colour.
#[must_use]
pub fn parse_hex(s: &str) -> Option<Rgb01> {
    let s = crate::js_trim(s);
    // The hash is optional; anything but 3 or 6 hex digits is refused
    let h = s.strip_prefix('#').unwrap_or(s);
    if !matches!(h.len(), 3 | 6) || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    // The three-digit form doubles each digit
    let full: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_owned() };
    let part = |at: usize| {
        let pair = full.get(at..at.saturating_add(2))?;
        u8::from_str_radix(pair, 16).ok().map(|v| f64::from(v) / 255.0)
    };
    Some([part(0)?, part(2)?, part(4)?])
}

/// sRGB (0..1) to `OKLab`.
#[must_use]
pub fn to_oklab(c: Rgb01) -> [f64; 3] {
    // Linearise, then the OKLab matrices (Ottosson)
    let [r, g, b] = c.map(decode);
    // Cone responses, cube-rooted
    let l = js::cbrt(0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b);
    let m = js::cbrt(0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b);
    let s = js::cbrt(0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b);
    [
        0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
    ]
}

/// `OKLab` to sRGB (0..1, clipped).
#[must_use]
pub fn from_oklab([big_l, a, b]: [f64; 3]) -> Rgb01 {
    // The inverse matrices, cubing the cone responses, then gamma encoding
    let l = js::pow(big_l + 0.396_337_777_4 * a + 0.215_803_757_3 * b, 3.0);
    let m = js::pow(big_l - 0.105_561_345_8 * a - 0.063_854_172_8 * b, 3.0);
    let s = js::pow(big_l - 0.089_484_177_5 * a - 1.291_485_548 * b, 3.0);
    // Cone responses to linear sRGB, clipped to the gamut
    [
        clamp01(encode(4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s)),
        clamp01(encode(-1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s)),
        clamp01(encode(-0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s)),
    ]
}

/// Mixes two display colours at `t`, in display RGB (Classic) or in `OKLab` (Perceptual).
#[must_use]
pub fn mix_colors(a: Rgb01, b: Rgb01, t: f64, perceptual: bool) -> Rgb01 {
    let lerp = |p: [f64; 3], q: [f64; 3]| {
        let ([x0, y0, z0], [x1, y1, z1]) = (p, q);
        [x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, z0 + (z1 - z0) * t]
    };
    // Classic gradients mix channel by channel; Perceptual ones mix lightness and chroma
    if perceptual { from_oklab(lerp(to_oklab(a), to_oklab(b))) } else { lerp(a, b) }
}
