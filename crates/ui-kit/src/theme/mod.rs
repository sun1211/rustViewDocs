//! Design tokens (port of `$SRC` `packages/tokens/src/index.ts`, values from the design file's `tokens-json`).
//! This module and `style` are the only places of the UI that hold a colour or a size literal (`cargo xtask ui-rule`).

mod breakpoint;
mod tokens;

pub use breakpoint::Breakpoint;
use eframe::egui::Color32;
pub use tokens::*;
pub use vd_contracts::{AppTheme, PaperTheme};

/// A colour as `0xRRGGBBAA`, straight alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub u32);

impl Rgba {
    /// The colour as `egui` draws it.
    pub fn color32(self) -> Color32 {
        // Big-endian bytes of 0xRRGGBBAA are r, g, b, a; egui premultiplies here
        let [r, g, b, a] = self.0.to_be_bytes();
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }
}

impl ColorToken {
    /// The value in a theme.
    pub const fn rgba(self, theme: AppTheme) -> Rgba {
        // Each token carries both values; the theme picks one
        let (light, dark) = self.values();
        match theme {
            AppTheme::Light => light,
            AppTheme::Dark => dark,
        }
    }

    /// The value in a theme, ready to draw.
    pub fn color32(self, theme: AppTheme) -> Color32 {
        self.rgba(theme).color32()
    }
}

/// One layer of a shadow, CSS px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowLayer {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub color: Rgba,
}

/// A type style: size and line height in CSS px, weight, family and letter spacing in em.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypeStyle {
    pub size: f32,
    pub line: f32,
    pub weight: u16,
    pub mono: bool,
    pub tracking_em: f32,
}

/// The brand gradient: a CSS angle and colour stops in percent. It marks the active document and progress only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gradient {
    pub angle_deg: f32,
    pub stops: &'static [(ColorToken, f32)],
}

/// Rose, violet, sky at 110 degrees; the stops are tokens, so the gradient follows the theme.
pub const BRAND_GRADIENT: Gradient = Gradient {
    angle_deg: 110.0,
    stops: &[(ColorToken::HueRose, 0.0), (ColorToken::HueViolet, 45.0), (ColorToken::HueSky, 100.0)],
};

/// The value of one token, whatever its kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TokenValue {
    Color(Rgba),
    Px(f32),
    Int(i32),
    Shadow(&'static [ShadowLayer]),
    Fonts(&'static [&'static str]),
    Gradient(Gradient),
}

/// A token by its design name (the CSS custom property without `--`), in a theme.
pub fn token(name: &str, theme: AppTheme) -> Option<TokenValue> {
    // Colours differ per theme; every other token is shared
    let color = ColorToken::ALL.iter().find(|t| t.name() == name);
    color
        .map(|t| TokenValue::Color(t.rgba(theme)))
        .or_else(|| SCALARS.iter().find(|(n, _)| *n == name).map(|(_, value)| *value))
}

/// Page paper and ink (`$SRC` `PAPER`): the reading paper of a document, not part of the chrome themes.
pub const fn paper(paper: PaperTheme) -> (Rgba, Rgba) {
    // (paper, ink)
    match paper {
        PaperTheme::Light => (Rgba(0xFFFF_FFFF), Rgba(0x0000_00FF)),
        PaperTheme::Dark => (Rgba(0x1E1E_1EFF), Rgba(0xE6E6_E6FF)),
        PaperTheme::Sepia => (Rgba(0xF4EC_D8FF), Rgba(0x5B46_36FF)),
    }
}

/// Gap between pages in the continuous paged viewer (`space-4`).
pub const PAGE_GAP: f32 = SPACE_4;
/// Zoom-independent padding around the page column (`space-5`).
pub const CANVAS_PADDING: f32 = SPACE_5;

// The focus ring of the design's `:focus-visible` rule
pub const FOCUS_RING_WIDTH: f32 = 2.0;
pub const FOCUS_RING_OFFSET: f32 = 1.0;
pub const FOCUS_RING_COLOR: ColorToken = ColorToken::Accent;

// Motion, from the transitions and animations of the design stylesheet
/// Hover, pressed and tooltip fade.
pub const TRANSITION_MS: u32 = 100;
/// The switch knob.
pub const SWITCH_TRANSITION_MS: u32 = 120;
/// How long the pointer rests before a tooltip shows.
pub const TOOLTIP_DELAY_MS: u32 = 500;
/// The shake of an invalid page number, and how far it moves to each side.
pub const SHAKE_MS: u32 = 150;
pub const SHAKE_PX: f32 = 3.0;
/// Milliseconds in a second: the motion tokens are in ms, `egui` counts seconds.
pub const MS_PER_S: f64 = 1000.0;
/// One turn of the spinner.
pub const SPIN_MS: u32 = 800;

// Units the widgets reckon in
/// The opacity of an element that no rule fades.
pub const OPAQUE: f32 = 1.0;
/// A hairline is never thinner than one device pixel.
pub const DEVICE_PIXEL: f32 = 1.0;
/// Percent of the whole.
pub const PERCENT: f32 = 100.0;

// Icon geometry (design "Iconography"): paths on a 24-unit grid, round stroke, the "more" glyph as three dots
pub const ICON_GRID: f32 = 24.0;
pub const ICON_STROKE: f32 = 1.5;
pub const ICON_DOT_RADIUS: f32 = 1.6;
pub const ICON_DOTS_X: [f32; 3] = [5.0, 12.0, 19.0];

/// The theme to show: the saved choice, or, while none is saved yet (first launch), what the system prefers.
pub fn resolve_theme(preference: Option<AppTheme>, system_prefers_dark: bool) -> AppTheme {
    // A saved choice always wins, whatever the system does later
    let system = if system_prefers_dark { AppTheme::Dark } else { AppTheme::Light };
    preference.unwrap_or(system)
}
