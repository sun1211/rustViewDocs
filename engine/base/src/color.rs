//! Units and colours (`$SRC` `color.ts`). Colours are "#rrggbb" strings and channels stay `f64` as in `$SRC`, so a
//! half-way value rounds the same way.

use crate::js;

pub const EMU_PER_PT: f64 = 12700.0;

#[must_use]
pub fn emu_to_pt(emu: f64) -> f64 {
    emu / EMU_PER_PT
}

/// Twips are twentieths of a point.
#[must_use]
pub fn twip_to_pt(twips: f64) -> f64 {
    twips / 20.0
}

/// Six hex digits from a file as `#rrggbb`; anything else is no colour.
#[must_use]
pub fn hex6(value: Option<&str>) -> Option<String> {
    let v = value?;
    (v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("#{}", v.to_ascii_lowercase()))
}

#[must_use]
pub fn clamp01(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

/// `parseInt(text, 16)`: the leading hex digits; NaN when there are none.
fn parse_hex(text: Option<&str>) -> f64 {
    let digits = text.unwrap_or_default().chars().map_while(|c| c.to_digit(16));
    digits.fold(None, |value: Option<f64>, d| Some(value.unwrap_or(0.0) * 16.0 + f64::from(d))).unwrap_or(f64::NAN)
}

/// The three channels, 0 to 255. A missing channel is NaN, as `$SRC` computes it.
#[must_use]
pub fn rgb(hex: &str) -> [f64; 3] {
    let h = hex.replacen('#', "", 1);
    let channel = |from: usize, to: usize| parse_hex(h.get(from..to.min(h.len())));
    [channel(0, 2), channel(2, 4), channel(4, 6)]
}

#[must_use]
pub fn to_hex(r: f64, g: f64, b: f64) -> String {
    // NaN survives $SRC's clamp and prints as "NaN"
    let channel = |x: f64| {
        if x.is_nan() { "NaN".to_owned() } else { format!("{:02x}", js::to_u8(js::round(x.clamp(0.0, 255.0)))) }
    };
    format!("#{}{}{}", channel(r), channel(g), channel(b))
}

/// Linear interpolation per channel.
#[must_use]
pub fn mix(a: &str, b: &str, t: f64) -> String {
    let ([r1, g1, b1], [r2, g2, b2]) = (rgb(a), rgb(b));
    to_hex(r1 + (r2 - r1) * t, g1 + (g2 - g1) * t, b1 + (b2 - b1) * t)
}

/// Standard RGB → HSL (all of h, s, l in 0..1), to change lightness without shifting hue.
fn rgb_to_hsl([r, g, b]: [f64; 3]) -> [f64; 3] {
    let (r, g, b) = (r / 255.0, g / 255.0, b / 255.0);
    // Lightness is the middle of the largest and smallest channel
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    // Grey: no hue or saturation
    if max == min {
        return [0.0, 0.0, l];
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    // The hue sector depends on the largest channel
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h / 6.0, s, l]
}

fn hsl_to_rgb([h, s, l]: [f64; 3]) -> [f64; 3] {
    // Grey has no hue: every channel is the lightness
    if s == 0.0 {
        return [l * 255.0; 3];
    }
    // q and p are the highest and lowest channel values of this lightness and saturation
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    // The four branches of the standard hue ramp
    let ramp = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 1.0 / 2.0 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [ramp(h + 1.0 / 3.0) * 255.0, ramp(h) * 255.0, ramp(h - 1.0 / 3.0) * 255.0]
}

fn with_lightness(color: &str, lightness: impl Fn(f64) -> f64) -> String {
    let [h, s, l] = rgb_to_hsl(rgb(color));
    let [r, g, b] = hsl_to_rgb([h, s, clamp01(lightness(l))]);
    to_hex(r, g, b)
}

/// Excel/Word tint (-1..1): negative darkens, positive lightens.
#[must_use]
pub fn apply_tint(color: &str, tint: f64) -> String {
    // No tint leaves the colour exactly as written
    if tint == 0.0 || tint.is_nan() {
        return color.to_owned();
    }
    with_lightness(color, |l| if tint < 0.0 { l * (1.0 + tint) } else { l * (1.0 - tint) + tint })
}

/// DrawingML `lumMod`/`lumOff`, both fractions.
#[must_use]
pub fn apply_lum(color: &str, modulate: f64, offset: f64) -> String {
    with_lightness(color, |l| l * modulate + offset)
}

/// Approximate relative luminance, to choose readable text on a fill.
#[must_use]
pub fn luminance(color: &str) -> f64 {
    let [r, g, b] = rgb(color);
    (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0
}
