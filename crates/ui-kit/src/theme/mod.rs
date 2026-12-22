//! Design tokens (port of `$SRC` `packages/tokens/src/index.ts`, values from the design file's `tokens-json`).

use eframe::egui::Color32;
pub use vd_contracts::AppTheme;

/// A colour as `0xRRGGBBAA`, straight alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub u32);

impl Rgba {
    /// The colour as `egui` draws it.
    pub fn color32(self) -> Color32 {
        todo!()
    }
}

/// The theme to show: the saved choice, or, while none is saved, what the system prefers.
pub fn resolve_theme(_preference: Option<AppTheme>, _system_prefers_dark: bool) -> AppTheme {
    todo!()
}

/// A colour token of the design system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorToken(pub usize);
