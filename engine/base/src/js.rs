//! The numbers and strings of JavaScript (RECIPES "engine"). The engine port calls these wherever `$SRC` relies on
//! what V8 does; Rust's own operators differ in ways that move pixels.

/// `Math.round`: half goes up (-2.5 → -2), and values in [-0.5, 0) give -0.
#[must_use]
pub fn round(x: f64) -> f64 {
    let floor = x.floor();
    let rounded = if x - floor >= 0.5 { floor + 1.0 } else { floor };
    // A zero result keeps the sign of the input; NaN and the infinities pass through the arithmetic unchanged
    if rounded == 0.0 { rounded.copysign(x) } else { rounded }
}

/// `x | 0`: the low 32 bits of the truncated value, as signed. `as i32` would saturate instead of wrapping.
#[must_use]
pub fn to_i32(x: f64) -> i32 {
    to_u32(x) as i32
}

/// `x >>> 0`.
#[must_use]
pub fn to_u32(x: f64) -> u32 {
    // NaN and the infinities become 0
    if !x.is_finite() {
        return 0;
    }
    x.trunc().rem_euclid(4_294_967_296.0) as u32
}

/// A store into a `Uint8Array`: wraps (300 → 44).
#[must_use]
pub fn to_u8(x: f64) -> u8 {
    to_u32(x) as u8
}

/// A store into a `Uint8ClampedArray`: clamps, and rounds half to even.
#[must_use]
pub fn to_u8_clamped(x: f64) -> u8 {
    // `as` turns NaN into 0, which is what the clamped array does
    x.round_ties_even().clamp(0.0, 255.0) as u8
}

/// `Math.fround`, and what a `Float32Array` store keeps.
#[must_use]
pub fn fround(x: f64) -> f64 {
    f64::from(x as f32)
}

pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}
pub fn tan(x: f64) -> f64 {
    libm::tan(x)
}
pub fn asin(x: f64) -> f64 {
    libm::asin(x)
}
pub fn acos(x: f64) -> f64 {
    libm::acos(x)
}
pub fn atan(x: f64) -> f64 {
    libm::atan(x)
}
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}
/// `Math.log`.
pub fn ln(x: f64) -> f64 {
    libm::log(x)
}
pub fn log10(x: f64) -> f64 {
    libm::log10(x)
}
pub fn cbrt(x: f64) -> f64 {
    libm::cbrt(x)
}

/// `Math.pow`. `std` matched V8 where `libm` did not (P0-04).
#[must_use]
pub fn pow(x: f64, y: f64) -> f64 {
    // JavaScript gives NaN where C gives 1: a NaN exponent, and ±1 to an infinite power
    if y.is_nan() || (y.is_infinite() && x.abs() == 1.0) {
        return f64::NAN;
    }
    x.powf(y)
}

/// `Math.hypot` as V8 computes it: scaled by the larger magnitude, summed with Kahan compensation. The C library's
/// `hypot` differs from it in the last bit.
#[must_use]
pub fn hypot(x: f64, y: f64) -> f64 {
    let (a, b) = (x.abs(), y.abs());
    // Infinity wins over NaN, as in JavaScript
    if a.is_infinite() || b.is_infinite() {
        return f64::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    // Dividing by the larger magnitude keeps the squares from overflowing
    let max = a.max(b);
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0f64, 0.0f64);
    // Kahan summation: `compensation` carries the bits the previous addition lost
    for v in [a, b] {
        let n = v / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// NaN and the infinities as JavaScript prints them.
fn non_finite(x: f64) -> Option<String> {
    // `None` for an ordinary number, so callers return early only for these three
    // The infinities carry their sign; NaN never does
    if x.is_nan() {
        Some("NaN".into())
    } else if x.is_infinite() {
        Some(if x > 0.0 { "Infinity" } else { "-Infinity" }.into())
    } else {
        None
    }
}

/// `-` for values below zero; -0 prints without it, as in JavaScript.
fn sign(x: f64) -> &'static str {
    if x < 0.0 { "-" } else { "" }
}

/// The digits of `d.ddde±x` as Rust writes them, and the exponent.
fn split_scientific(text: &str) -> (Vec<u8>, i64) {
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
    (mantissa.bytes().filter(u8::is_ascii_digit).collect(), exponent.parse().unwrap_or(0))
}

/// The exact decimal digits of |x| (no rounding: an f64 has at most 767 significant digits) and its exponent.
fn exact(x: f64) -> (Vec<u8>, i64) {
    split_scientific(&format!("{:.800e}", x.abs()))
}

/// Keeps `keep` digits, rounding half up on the exact value, as `toFixed` and `toPrecision` do. Returns true when
/// the carry added a leading digit (999 → 100 one decade higher).
fn round_digits(digits: &mut Vec<u8>, keep: usize) -> bool {
    let up = digits.get(keep).is_some_and(|d| *d >= b'5');
    digits.resize(keep, b'0');
    if !up {
        return false;
    }
    // Carry from the right, turning 9s into 0s
    for digit in digits.iter_mut().rev() {
        if *digit == b'9' {
            *digit = b'0';
        } else {
            *digit = digit.saturating_add(1);
            return false;
        }
    }
    // Every kept digit was 9: the value is now 1 followed by zeros
    digits.insert(0, b'1');
    true
}

fn text(digits: &[u8]) -> String {
    digits.iter().map(|d| char::from(*d)).collect()
}

/// `d.ddd` from digits.
fn dotted(digits: &[u8]) -> String {
    let (head, tail) = digits.split_at(digits.len().min(1));
    if tail.is_empty() { text(head) } else { format!("{}.{}", text(head), text(tail)) }
}

/// Digits whose first one stands at 10^`exponent`, written without an exponent.
fn positional(digits: &[u8], exponent: i64) -> String {
    // Below 1: zeros between the point and the first digit
    // Otherwise pad to the point with zeros, or split the digits around it
    if exponent < 0 {
        let zeros = "0".repeat(usize::try_from(exponent.saturating_neg().saturating_sub(1)).unwrap_or(0));
        return format!("0.{zeros}{}", text(digits));
    }
    let whole = usize::try_from(exponent).unwrap_or(0).saturating_add(1);
    if digits.len() <= whole {
        return format!("{}{}", text(digits), "0".repeat(whole.saturating_sub(digits.len())));
    }
    let (head, tail) = digits.split_at(whole);
    format!("{}.{}", text(head), text(tail))
}

/// The fewest digits that read back as `x`, and the exponent.
fn shortest(x: f64) -> (Vec<u8>, i64) {
    let short = format!("{x:e}");
    let (digits, exponent) = split_scientific(&short);
    // When two such strings are equally close, JavaScript takes the even one; Rust's `{:e}` may not. Formatting
    // to the same number of digits rounds half to even, and is used when it still reads back as `x`
    let even = format!("{x:.*e}", digits.len().saturating_sub(1));
    if even.parse() == Ok(x) { split_scientific(&even) } else { (digits, exponent) }
}

/// `String(n)`.
#[must_use]
pub fn number_to_string(x: f64) -> String {
    if let Some(s) = non_finite(x) {
        return s;
    }
    if x == 0.0 {
        return "0".into();
    }
    let (digits, exponent) = shortest(x.abs());
    // JavaScript switches to an exponent below 1e-6 and from 1e21
    // Then lay the digits out as ECMAScript does
    let body = if (-7 < exponent) && (exponent < 21) {
        positional(&digits, exponent)
    } else {
        let mark = if exponent < 0 { "-" } else { "+" };
        format!("{}e{mark}{}", dotted(&digits), exponent.unsigned_abs())
    };
    format!("{}{body}", sign(x))
}

/// `n.toFixed(places)`, for 0 to 100 places.
#[must_use]
pub fn to_fixed(x: f64, places: usize) -> String {
    if let Some(s) = non_finite(x) {
        return s;
    }
    // From 1e21 JavaScript falls back to String(n)
    if x.abs() >= 1e21 {
        return number_to_string(x);
    }
    let places = places.min(100);
    let (mut digits, exponent) = exact(x);
    // Digits from the leading one down to the last requested place; negative means the value rounds to 0 or 1 unit
    let keep = exponent.saturating_add(1).saturating_add(i64::try_from(places).unwrap_or(0));
    let mut units = if x == 0.0 || keep < 0 {
        Vec::new()
    } else {
        round_digits(&mut digits, usize::try_from(keep).unwrap_or(0));
        digits
    };
    // Pad so there is at least one digit before the point
    let width = places.saturating_add(1);
    if units.len() < width {
        let mut padded = vec![b'0'; width.saturating_sub(units.len())];
        padded.append(&mut units);
        units = padded;
    }
    let (whole, fraction) = units.split_at(units.len().saturating_sub(places));
    let point = if places == 0 { "" } else { "." };
    format!("{}{}{point}{}", sign(x), text(whole), text(fraction))
}

/// `n.toPrecision(precision)`, for 1 to 100 digits.
#[must_use]
pub fn to_precision(x: f64, precision: usize) -> String {
    if let Some(s) = non_finite(x) {
        return s;
    }
    // Zero has no leading digit to take an exponent from
    // Rounding can add a digit (99.9 to 2 digits is 1.0e+2): move the exponent with it
    let precision = precision.clamp(1, 100);
    let (mut digits, mut exponent) = if x == 0.0 { (Vec::new(), 0) } else { exact(x) };
    if round_digits(&mut digits, precision) {
        exponent = exponent.saturating_add(1);
        digits.truncate(precision);
    }
    // Fixed notation only while every kept digit stays significant
    let body = if exponent < -6 || exponent >= i64::try_from(precision).unwrap_or(0) {
        let mark = if exponent < 0 { "-" } else { "+" };
        format!("{}e{mark}{}", dotted(&digits), exponent.unsigned_abs())
    } else {
        positional(&digits, exponent)
    };
    format!("{}{body}", sign(x))
}

/// `n.toExponential(places)`, for 0 to 100 places.
#[must_use]
pub fn to_exponential(x: f64, places: usize) -> String {
    if let Some(s) = non_finite(x) {
        return s;
    }
    // One digit before the point plus the requested places
    // The same carry rule as `to_precision`
    let keep = places.min(100).saturating_add(1);
    let (mut digits, mut exponent) = if x == 0.0 { (Vec::new(), 0) } else { exact(x) };
    if round_digits(&mut digits, keep) {
        exponent = exponent.saturating_add(1);
        digits.truncate(keep);
    }
    let mark = if exponent < 0 { "-" } else { "+" };
    format!("{}{}e{mark}{}", sign(x), dotted(&digits), exponent.unsigned_abs())
}

/// `s.length`: UTF-16 code units, the unit of every offset that leaves the engine.
#[must_use]
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `s.charCodeAt(i)`; `None` past the end (NaN in JavaScript).
#[must_use]
pub fn char_code_at(s: &str, index: usize) -> Option<u16> {
    s.encode_utf16().nth(index)
}

/// `s.slice(start, end)` in UTF-16 units; negative counts from the end. Half of a surrogate pair cut off by the
/// range becomes U+FFFD, because a Rust string cannot hold it.
#[must_use]
pub fn slice(s: &str, start: i64, end: Option<i64>) -> String {
    // Indices are clamped into the string; a start past the end gives an empty result
    let units: Vec<u16> = s.encode_utf16().collect();
    let len = i64::try_from(units.len()).unwrap_or(i64::MAX);
    let clamp = |i: i64| usize::try_from(if i < 0 { len.saturating_add(i).max(0) } else { i.min(len) }).unwrap_or(0);
    let (from, to) = (clamp(start), clamp(end.unwrap_or(len)));
    String::from_utf16_lossy(units.get(from..to).unwrap_or_default())
}

/// `Number(text)`: white space around it is ignored, nothing is 0, `0x`/`0o`/`0b` have no sign, anything else is NaN.
#[must_use]
pub fn to_number(text: &str) -> f64 {
    let text = text.trim_matches(vd_doc_rules::find::is_js_space);
    if text.is_empty() {
        return 0.0;
    }
    // Prefixed integers, added up digit by digit so that a long one rounds instead of failing
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = text.get(..2).filter(|head| head.eq_ignore_ascii_case(prefix)).and(text.get(2..)) {
            let value =
                digits.chars().try_fold(0.0, |sum, c| c.to_digit(radix).map(|d| sum * f64::from(radix) + f64::from(d)));
            return value.filter(|_| !digits.is_empty()).unwrap_or(f64::NAN);
        }
    }
    // What is left is a decimal number, possibly signed, or an infinity
    match text.strip_prefix(['+', '-']).unwrap_or(text) {
        "Infinity" if text.starts_with('-') => f64::NEG_INFINITY,
        "Infinity" => f64::INFINITY,
        // Rust also reads "inf" and "nan", which JavaScript does not: allow only the characters of a decimal number
        body if body.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-')) => {
            text.parse().unwrap_or(f64::NAN)
        }
        _ => f64::NAN,
    }
}
