//! One named entry per `.vd-*` rule of the design stylesheet that the desktop shows (ARCHITECTURE §21.2). Widgets take
//! every number and colour from here or from `theme`. A state variant is its own entry (`VD_BTN_HOVER`,
//! `VD_BTN_IS_PRIMARY`); `[F-UI-17]` compares all of them with the design file.

pub mod app;
pub mod design;
mod rules;

pub use rules::*;

use crate::theme::{AppTheme, ColorToken, Rgba, ShadowLayer};

/// A CSS length, CSS px unless it says otherwise.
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
    /// A colour the design writes out instead of naming a token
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

impl Paint {
    /// The one colour of the paint in a theme; `None` when the widget has to decide (gradient, inherited, toast tone).
    pub fn rgba(self, theme: AppTheme) -> Option<Rgba> {
        // Plain paints are their own colour
        match self {
            Paint::Token(token) => Some(token.rgba(theme)),
            Paint::Literal(color) => Some(color),
            Paint::Transparent => Some(Rgba(0)),
            // Mixing with transparent keeps the hue and scales the alpha, which is the low byte
            Paint::Mix(token, percent) => {
                let [r, g, b, a] = token.rgba(theme).0.to_be_bytes();
                let alpha = (f32::from(a) * percent / 100.0).round() as u8;
                Some(Rgba(u32::from_be_bytes([r, g, b, alpha])))
            }
            Paint::Inherit | Paint::CurrentColor | Paint::BrandGradient | Paint::Tone | Paint::ToneInk => None,
        }
    }
}

/// The stroke pattern of a border or outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineStyle {
    Solid,
    Dashed,
}

/// A border or outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub width: f32,
    pub style: LineStyle,
    pub paint: Paint,
}

/// The `font` shorthand: size and line height in CSS px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Font {
    pub italic: bool,
    pub weight: u16,
    pub size: f32,
    pub line: f32,
    pub mono: bool,
}

/// The `flex` shorthand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Flex {
    None,
    Grow(f32),
    Basis { grow: f32, shrink: f32, px: f32 },
}

/// The `transform` of a rule.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Transform {
    None,
    TranslateX(Len),
}

/// One declaration of a rule. Box sides are top, right, bottom, left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Decl {
    // Size and place
    Width(Len),
    Height(Len),
    MinWidth(Len),
    MinHeight(Len),
    MaxWidth(Len),
    MaxHeight(Len),
    Top(Len),
    Right(Len),
    Bottom(Len),
    Left(Len),
    Inset(Len),
    // Spacing
    Padding([f32; 4]),
    PaddingTop(f32),
    PaddingBottom(f32),
    PaddingLeft(f32),
    Margin([Len; 4]),
    MarginTop(Len),
    MarginRight(Len),
    MarginBottom(Len),
    MarginLeft(Len),
    Gap(f32),
    // Corners, fills and lines
    Radius([f32; 4]),
    RadiusInherit,
    Background(Paint),
    Color(Paint),
    BorderColor(Paint),
    BorderTopColor(Paint),
    BorderRightColor(Paint),
    BorderBottomColor(Paint),
    AccentColor(Paint),
    Tone(Paint),
    ToneInk(Paint),
    /// `None` is `border: 0`
    Border(Option<Line>),
    BorderTop(Line),
    BorderRight(Line),
    BorderBottom(Line),
    BorderWidth([f32; 4]),
    Outline(Line),
    OutlineOffset(f32),
    /// Empty for `box-shadow: none`
    Shadow(&'static [ShadowLayer]),
    // Type
    Font(Font),
    FontInherit,
    FontSize(f32),
    FontWeight(u16),
    LineHeight(f32),
    LetterSpacingEm(f32),
    // Effects and motion
    Opacity(f32),
    Brightness(f32),
    Transition {
        property: &'static str,
        ms: u32,
        delay_ms: u32,
    },
    TransitionDelayMs(u32),
    Animation {
        name: &'static str,
        ms: u32,
        repeats: bool,
    },
    Transform(Transform),
    // Layout numbers
    Flex(Flex),
    ZIndex(i32),
    AspectRatio(f32, f32),
    StrokeWidth(f32),
    BorderSpacing(f32),
    /// The smallest column of an auto-filling grid
    GridColumnMin(f32),
    /// A declaration with no number or colour in it: property and value
    Keyword(&'static str, &'static str),
}

/// A named rule of the design stylesheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rule {
    pub selector: &'static str,
    pub decls: &'static [Decl],
}

/// A getter for one property; a later declaration wins, as in CSS.
macro_rules! getters {
    ($($name:ident: $variant:ident -> $type:ty),+ $(,)?) => {
        impl Rule {
            $(
                #[doc = concat!("The `", stringify!($variant), "` of the rule, when it sets one.")]
                pub fn $name(&self) -> Option<$type> {
                    self.decls.iter().rev().find_map(|decl| match decl {
                        Decl::$variant(value) => Some(*value),
                        _ => None,
                    })
                }
            )+
        }
    };
}

getters! {
    width: Width -> Len,
    height: Height -> Len,
    min_width: MinWidth -> Len,
    min_height: MinHeight -> Len,
    max_width: MaxWidth -> Len,
    max_height: MaxHeight -> Len,
    padding: Padding -> [f32; 4],
    padding_top: PaddingTop -> f32,
    padding_bottom: PaddingBottom -> f32,
    padding_left: PaddingLeft -> f32,
    margin: Margin -> [Len; 4],
    gap: Gap -> f32,
    radius: Radius -> [f32; 4],
    background: Background -> Paint,
    color: Color -> Paint,
    border_color: BorderColor -> Paint,
    border: Border -> Option<Line>,
    border_top: BorderTop -> Line,
    border_bottom: BorderBottom -> Line,
    border_top_color: BorderTopColor -> Paint,
    outline: Outline -> Line,
    outline_offset: OutlineOffset -> f32,
    shadow: Shadow -> &'static [ShadowLayer],
    font: Font -> Font,
    opacity: Opacity -> f32,
    brightness: Brightness -> f32,
    font_size: FontSize -> f32,
    font_weight: FontWeight -> u16,
    letter_spacing_em: LetterSpacingEm -> f32,
    flex: Flex -> Flex,
    grid_column_min: GridColumnMin -> f32,
    line_height: LineHeight -> f32,
    margin_top: MarginTop -> Len,
    margin_bottom: MarginBottom -> Len,
    margin_left: MarginLeft -> Len,
    margin_right: MarginRight -> Len,
    tone: Tone -> Paint,
    tone_ink: ToneInk -> Paint,
    top: Top -> Len,
    right: Right -> Len,
    bottom: Bottom -> Len,
}

/// The entry of a selector.
pub fn rule(selector: &str) -> Option<&'static Rule> {
    RULES.iter().copied().find(|rule| rule.selector == selector)
}
