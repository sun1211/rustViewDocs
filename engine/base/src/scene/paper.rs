//! Paper themes: how document colours are mapped on dark and sepia paper (`$SRC` `scene/paper.ts`).

use vd_contracts::PaperTheme;

use crate::{color, js};

/// The paper and ink of a theme.
#[must_use]
pub fn paper_colors(paper: PaperTheme) -> (&'static str, &'static str) {
    // The values of the three paper themes
    match paper {
        PaperTheme::Light => ("#ffffff", "#000000"),
        PaperTheme::Dark => ("#1e1e1e", "#e6e6e6"),
        PaperTheme::Sepia => ("#f4ecd8", "#5b4636"),
    }
}

/// A document colour on the themed paper. Pictures are never remapped.
#[must_use]
pub fn map_color(hex: &str, paper: PaperTheme) -> String {
    if paper == PaperTheme::Light {
        return hex.to_owned();
    }
    let [r, g, b] = color::rgb(hex).map(|c| c / 255.0);
    if !(r.is_finite() && g.is_finite() && b.is_finite()) {
        return hex.to_owned();
    }
    // The alpha byte of an eight digit colour is kept
    let digits = hex.replacen('#', "", 1);
    let alpha = if digits.len() >= 8 { digits.get(6..8).unwrap_or_default() } else { "" };
    if paper == PaperTheme::Sepia {
        // Near white becomes the paper, near black the ink, the rest stays
        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let (sheet, ink) = paper_colors(PaperTheme::Sepia);
        return match () {
            () if l > 0.92 => format!("{sheet}{alpha}"),
            () if l < 0.15 => format!("{ink}{alpha}"),
            () => hex.to_owned(),
        };
    }
    // Dark: lightness inverted, hue kept
    let k = 1.0 - r.max(g).max(b) - r.min(g).min(b);
    let channel = |v: f64| js::to_u8(js::round((v + k).clamp(0.0, 1.0) * 255.0));
    format!("#{:02x}{:02x}{:02x}{alpha}", channel(r), channel(g), channel(b))
}
