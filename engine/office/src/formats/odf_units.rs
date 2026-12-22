//! ODF length units to points (`$SRC` `formats/odf-units.ts`).

/// "2.5cm", "10mm", "1in", "12pt", "16px", "0.5em" in points; `None` when it is not a length.
#[must_use]
pub fn odf_length(value: &str, em_base: f64) -> Option<f64> {
    let value = value.trim();
    // Number with an optional unit; unitless values are points
    let digits = value.strip_prefix('-').unwrap_or(value);
    let end = digits.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(digits.len());
    if end == 0 {
        return None;
    }
    // The number keeps its sign; the rest of the text is the unit
    let split = value.len().saturating_sub(digits.len()).saturating_add(end);
    let (number, unit) = value.split_at_checked(split)?;
    let n: f64 = number.parse().ok().filter(|n: &f64| n.is_finite())?;
    // Conversion factors to points
    match unit.trim_start() {
        "cm" => Some(n * 72.0 / 2.54),
        "mm" => Some(n * 72.0 / 25.4),
        "in" => Some(n * 72.0),
        "pc" => Some(n * 12.0),
        "px" => Some(n * 0.75),
        "em" => Some(n * em_base),
        "pt" | "" => Some(n),
        _ => None,
    }
}
