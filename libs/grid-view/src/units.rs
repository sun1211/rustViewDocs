//! Sheet unit conversions, the only place sheet sizes change units (`$SRC` `grid-view/units.ts`).

/// Maximum digit width of the default font (Calibri 11) in CSS px, the unit of Excel column widths.
pub const MAX_DIGIT_WIDTH_CSS: f64 = 7.0;

/// Row height in points → CSS px.
#[must_use]
pub fn row_pt_to_css(pt: f64) -> f64 {
    (pt * 96.0) / 72.0
}

/// Column width in characters (as stored, padding included) → CSS px.
#[must_use]
pub fn col_chars_to_css(chars: f64) -> f64 {
    // `Math.round` of JavaScript takes a half upwards
    let px = chars * MAX_DIGIT_WIDTH_CSS;
    let below = px.floor();
    if px - below >= 0.5 { below + 1.0 } else { below }
}

/// Default column width when only the base width is known: characters plus 5 px padding, rounded up to 8 px.
#[must_use]
pub fn default_col_css(base_chars: f64) -> f64 {
    // Excel rounds to a multiple of 8 px (8 characters → 64 px)
    ((base_chars * MAX_DIGIT_WIDTH_CSS + 5.0) / 8.0).ceil() * 8.0
}

/// EMU (drawing offsets) → CSS px.
#[must_use]
pub fn emu_to_css(emu: f64) -> f64 {
    emu / 9525.0
}
