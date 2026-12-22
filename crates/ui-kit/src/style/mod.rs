//! One named entry per `.vd-*` rule of the design stylesheet that the desktop shows (ARCHITECTURE §21.2).

pub mod design;

use crate::theme::{ColorToken, Rgba};

/// A CSS length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Len {
    Px(f32),
    Percent(f32),
    Auto,
    /// `calc(<percent>% + <px>px)`
    Offset {
        percent: f32,
        px: f32,
    },
    /// `min(<px>px, <percent>%)`
    Min {
        px: f32,
        percent: f32,
    },
}

/// What fills a shape or colours text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Paint {
    Token(ColorToken),
    Literal(Rgba),
    Transparent,
    Inherit,
    CurrentColor,
    /// `color-mix(in srgb, <token> <percent>%, transparent)`
    Mix(ColorToken, f32),
    BrandGradient,
    /// The toast level colour
    Tone,
    /// The text colour on [`Paint::Tone`]
    ToneInk,
}

/// A named rule of the design stylesheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rule {
    pub selector: &'static str,
}
