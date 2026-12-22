//! Token values, generated once from the `tokens-json` block of `docs/design/viewdocs-design-system.html`; `[F-UI-02]`
//! compares every one of them with that file.

use super::{Rgba, ShadowLayer, TypeStyle};

/// A colour token of the design system; the order is the design's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorToken {
    Topbar,
    Canvas,
    Sidebar,
    Accent,
    OnAccent,
    AccentTint,
    Text,
    TextMuted,
    Border,
    BorderStrong,
    Hover,
    Pressed,
    Hit,
    HitCurrent,
    HitInk,
    Danger,
    Success,
    Page,
    PageInk,
    Gridline,
    Scrim,
    Stage,
    OnStage,
    StageBar,
    Tooltip,
    OnTooltip,
    Action,
    OnAction,
    OnBrand,
    HueSky,
    HueMint,
    HueAmber,
    HueRose,
    HueViolet,
}

impl ColorToken {
    /// Every colour token.
    pub const ALL: [ColorToken; 34] = [
        ColorToken::Topbar,
        ColorToken::Canvas,
        ColorToken::Sidebar,
        ColorToken::Accent,
        ColorToken::OnAccent,
        ColorToken::AccentTint,
        ColorToken::Text,
        ColorToken::TextMuted,
        ColorToken::Border,
        ColorToken::BorderStrong,
        ColorToken::Hover,
        ColorToken::Pressed,
        ColorToken::Hit,
        ColorToken::HitCurrent,
        ColorToken::HitInk,
        ColorToken::Danger,
        ColorToken::Success,
        ColorToken::Page,
        ColorToken::PageInk,
        ColorToken::Gridline,
        ColorToken::Scrim,
        ColorToken::Stage,
        ColorToken::OnStage,
        ColorToken::StageBar,
        ColorToken::Tooltip,
        ColorToken::OnTooltip,
        ColorToken::Action,
        ColorToken::OnAction,
        ColorToken::OnBrand,
        ColorToken::HueSky,
        ColorToken::HueMint,
        ColorToken::HueAmber,
        ColorToken::HueRose,
        ColorToken::HueViolet,
    ];

    /// The design name, the CSS custom property without `--`.
    pub const fn name(self) -> &'static str {
        // The names of the design's `tokens-json`, in its order:
        // surfaces and text,
        // borders, states and search hits,
        // page, slide show and tooltip,
        // actions and the gradient hues
        match self {
            ColorToken::Topbar => "topbar",
            ColorToken::Canvas => "canvas",
            ColorToken::Sidebar => "sidebar",
            ColorToken::Accent => "accent",
            ColorToken::OnAccent => "on-accent",
            ColorToken::AccentTint => "accent-tint",
            ColorToken::Text => "text",
            ColorToken::TextMuted => "text-muted",
            ColorToken::Border => "border",
            ColorToken::BorderStrong => "border-strong",
            ColorToken::Hover => "hover",
            ColorToken::Pressed => "pressed",
            ColorToken::Hit => "hit",
            ColorToken::HitCurrent => "hit-current",
            ColorToken::HitInk => "hit-ink",
            ColorToken::Danger => "danger",
            ColorToken::Success => "success",
            ColorToken::Page => "page",
            ColorToken::PageInk => "page-ink",
            ColorToken::Gridline => "gridline",
            ColorToken::Scrim => "scrim",
            ColorToken::Stage => "stage",
            ColorToken::OnStage => "on-stage",
            ColorToken::StageBar => "stage-bar",
            ColorToken::Tooltip => "tooltip",
            ColorToken::OnTooltip => "on-tooltip",
            ColorToken::Action => "action",
            ColorToken::OnAction => "on-action",
            ColorToken::OnBrand => "on-brand",
            ColorToken::HueSky => "hue-sky",
            ColorToken::HueMint => "hue-mint",
            ColorToken::HueAmber => "hue-amber",
            ColorToken::HueRose => "hue-rose",
            ColorToken::HueViolet => "hue-violet",
        }
    }

    /// The light and dark values.
    pub(super) const fn values(self) -> (Rgba, Rgba) {
        // Each pair is (light, dark), written as 0xRRGGBBAA
        // A colour with an alpha byte below FF is drawn over what is behind it:
        // the hover and pressed fills,
        // the scrim and the slide show bar
        // Page colours stay the same in both themes
        match self {
            ColorToken::Topbar => (Rgba(0xFFFF_FFFF), Rgba(0x171A_22FF)),
            ColorToken::Canvas => (Rgba(0xF2F3_F8FF), Rgba(0x0D0F_14FF)),
            ColorToken::Sidebar => (Rgba(0xF7F8_FBFF), Rgba(0x1215_1CFF)),
            ColorToken::Accent => (Rgba(0x2559_E8FF), Rgba(0x7DA2_FFFF)),
            ColorToken::OnAccent => (Rgba(0xFFFF_FFFF), Rgba(0x0D0F_14FF)),
            ColorToken::AccentTint => (Rgba(0xE9EF_FFFF), Rgba(0x1D27_45FF)),
            ColorToken::Text => (Rgba(0x1214_1CFF), Rgba(0xECEE_F5FF)),
            ColorToken::TextMuted => (Rgba(0x5960_75FF), Rgba(0xA3A9_BCFF)),
            ColorToken::Border => (Rgba(0xE4E6_EEFF), Rgba(0x272B_38FF)),
            ColorToken::BorderStrong => (Rgba(0x868D_A2FF), Rgba(0x6C73_89FF)),
            ColorToken::Hover => (Rgba(0x1214_1C0D), Rgba(0xECEE_F51A)),
            ColorToken::Pressed => (Rgba(0x1214_1C14), Rgba(0xECEE_F526)),
            ColorToken::Hit => (Rgba(0xFFF4_75FF), Rgba(0xFFF4_75FF)),
            ColorToken::HitCurrent => (Rgba(0xFF96_32FF), Rgba(0xFF96_32FF)),
            ColorToken::HitInk => (Rgba(0x1214_1CFF), Rgba(0x1214_1CFF)),
            ColorToken::Danger => (Rgba(0xC628_28FF), Rgba(0xFF8A_80FF)),
            ColorToken::Success => (Rgba(0x1580_3DFF), Rgba(0x5FD3_9AFF)),
            ColorToken::Page => (Rgba(0xFFFF_FFFF), Rgba(0xFFFF_FFFF)),
            ColorToken::PageInk => (Rgba(0x1214_1CFF), Rgba(0x1214_1CFF)),
            ColorToken::Gridline => (Rgba(0xE3E5_EBFF), Rgba(0x3A3F_4CFF)),
            ColorToken::Scrim => (Rgba(0x0B0D_1266), Rgba(0x0000_00A6)),
            ColorToken::Stage => (Rgba(0x0000_00FF), Rgba(0x0000_00FF)),
            ColorToken::OnStage => (Rgba(0xFFFF_FFFF), Rgba(0xFFFF_FFFF)),
            ColorToken::StageBar => (Rgba(0x1214_1CD9), Rgba(0x1214_1CD9)),
            ColorToken::Tooltip => (Rgba(0x1B1E_29FF), Rgba(0xECEE_F5FF)),
            ColorToken::OnTooltip => (Rgba(0xFFFF_FFFF), Rgba(0x1214_1CFF)),
            ColorToken::Action => (Rgba(0x1214_1CFF), Rgba(0xECEE_F5FF)),
            ColorToken::OnAction => (Rgba(0xFFFF_FFFF), Rgba(0x1214_1CFF)),
            ColorToken::OnBrand => (Rgba(0x1214_1CFF), Rgba(0x1214_1CFF)),
            ColorToken::HueSky => (Rgba(0x5BC8_FFFF), Rgba(0x3DB4_F2FF)),
            ColorToken::HueMint => (Rgba(0x34D3_99FF), Rgba(0x2FC4_8AFF)),
            ColorToken::HueAmber => (Rgba(0xFFB4_5AFF), Rgba(0xF5A4_41FF)),
            ColorToken::HueRose => (Rgba(0xFF7E_C0FF), Rgba(0xF26B_B2FF)),
            ColorToken::HueViolet => (Rgba(0xA476_FFFF), Rgba(0x9468_F5FF)),
        }
    }
}

// Spacing scale, CSS px
pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_5: f32 = 24.0;
pub const SPACE_6: f32 = 32.0;

// Corner radius, CSS px
pub const RADIUS_XS: f32 = 4.0;
pub const RADIUS_SM: f32 = 8.0;
pub const RADIUS_MD: f32 = 12.0;
pub const RADIUS_LG: f32 = 20.0;
pub const RADIUS_XL: f32 = 28.0;
pub const RADIUS_PILL: f32 = 999.0;

// Fixed sizes and breakpoints, CSS px
pub const TOPBAR_H: f32 = 52.0;
pub const STATUSBAR_H: f32 = 28.0;
pub const SIDEBAR_W: f32 = 240.0;
pub const CONTROL: f32 = 40.0;
pub const ICON: f32 = 20.0;
pub const SEARCHBAR_H: f32 = 48.0;
pub const CELLBAR_H: f32 = 32.0;
pub const PROGRESS_H: f32 = 4.0;
pub const BP_DESKTOP: f32 = 1200.0;
pub const BP_TABLET: f32 = 768.0;

// Stacking order of overlapping layers
pub const Z_STICKY: i32 = 10;
pub const Z_BARS: i32 = 20;
pub const Z_DRAWER: i32 = 30;
pub const Z_POPOVER: i32 = 40;
pub const Z_MODAL: i32 = 50;
pub const Z_TOAST: i32 = 60;

// The shadows the design allows
pub const SHADOW_CARD: &[ShadowLayer] = &[
    ShadowLayer { x: 0.0, y: 1.0, blur: 2.0, color: Rgba(0x1214_1C0A) },
    ShadowLayer { x: 0.0, y: 6.0, blur: 20.0, color: Rgba(0x1214_1C0F) },
];
pub const SHADOW_PAGE: &[ShadowLayer] = &[
    ShadowLayer { x: 0.0, y: 1.0, blur: 2.0, color: Rgba(0x1214_1C14) },
    ShadowLayer { x: 0.0, y: 4.0, blur: 14.0, color: Rgba(0x1214_1C14) },
];
pub const SHADOW_POPOVER: &[ShadowLayer] = &[ShadowLayer { x: 0.0, y: 8.0, blur: 28.0, color: Rgba(0x1214_1C26) }];
pub const SHADOW_MODAL: &[ShadowLayer] = &[ShadowLayer { x: 0.0, y: 20.0, blur: 60.0, color: Rgba(0x1214_1C40) }];

/// The sans font stack.
pub const FONT_SANS: &[&str] = &["Inter", "Segoe UI", "SF Pro Text", "system-ui", "-apple-system", "sans-serif"];
/// The mono font stack.
pub const FONT_MONO: &[&str] = &["SF Mono", "Cascadia Mono", "Consolas", "ui-monospace", "monospace"];

pub const UI_BODY: TypeStyle = TypeStyle { size: 14.0, line: 20.0, weight: 400, mono: false, tracking_em: 0.0 };
pub const UI_LABEL: TypeStyle = TypeStyle { size: 13.0, line: 20.0, weight: 500, mono: false, tracking_em: 0.0 };
pub const UI_SMALL: TypeStyle = TypeStyle { size: 12.0, line: 16.0, weight: 400, mono: false, tracking_em: 0.0 };
pub const UI_TITLE: TypeStyle = TypeStyle { size: 16.0, line: 24.0, weight: 500, mono: false, tracking_em: 0.0 };
pub const UI_DISPLAY: TypeStyle = TypeStyle { size: 24.0, line: 32.0, weight: 400, mono: false, tracking_em: -0.01 };
pub const UI_MONO: TypeStyle = TypeStyle { size: 13.0, line: 20.0, weight: 400, mono: true, tracking_em: 0.0 };

/// Every type style by its design name.
pub const TYPE_STYLES: [(&str, TypeStyle); 6] = [
    ("ui-body", UI_BODY),
    ("ui-label", UI_LABEL),
    ("ui-small", UI_SMALL),
    ("ui-title", UI_TITLE),
    ("ui-display", UI_DISPLAY),
    ("ui-mono", UI_MONO),
];

/// Every non-colour token by its design name.
pub(super) const SCALARS: &[(&str, super::TokenValue)] = &[
    // Lengths in CSS px
    ("space-1", super::TokenValue::Px(SPACE_1)),
    ("space-2", super::TokenValue::Px(SPACE_2)),
    ("space-3", super::TokenValue::Px(SPACE_3)),
    ("space-4", super::TokenValue::Px(SPACE_4)),
    ("space-5", super::TokenValue::Px(SPACE_5)),
    ("space-6", super::TokenValue::Px(SPACE_6)),
    ("radius-xs", super::TokenValue::Px(RADIUS_XS)),
    ("radius-sm", super::TokenValue::Px(RADIUS_SM)),
    ("radius-md", super::TokenValue::Px(RADIUS_MD)),
    ("radius-lg", super::TokenValue::Px(RADIUS_LG)),
    ("radius-xl", super::TokenValue::Px(RADIUS_XL)),
    ("radius-pill", super::TokenValue::Px(RADIUS_PILL)),
    ("topbar-h", super::TokenValue::Px(TOPBAR_H)),
    ("statusbar-h", super::TokenValue::Px(STATUSBAR_H)),
    ("sidebar-w", super::TokenValue::Px(SIDEBAR_W)),
    ("control", super::TokenValue::Px(CONTROL)),
    ("icon", super::TokenValue::Px(ICON)),
    ("searchbar-h", super::TokenValue::Px(SEARCHBAR_H)),
    ("cellbar-h", super::TokenValue::Px(CELLBAR_H)),
    ("progress-h", super::TokenValue::Px(PROGRESS_H)),
    ("bp-desktop", super::TokenValue::Px(BP_DESKTOP)),
    ("bp-tablet", super::TokenValue::Px(BP_TABLET)),
    // Layer numbers
    ("z-sticky", super::TokenValue::Int(Z_STICKY)),
    ("z-bars", super::TokenValue::Int(Z_BARS)),
    ("z-drawer", super::TokenValue::Int(Z_DRAWER)),
    ("z-popover", super::TokenValue::Int(Z_POPOVER)),
    ("z-modal", super::TokenValue::Int(Z_MODAL)),
    ("z-toast", super::TokenValue::Int(Z_TOAST)),
    // Shadows and font stacks
    ("shadow-card", super::TokenValue::Shadow(SHADOW_CARD)),
    ("shadow-page", super::TokenValue::Shadow(SHADOW_PAGE)),
    ("shadow-popover", super::TokenValue::Shadow(SHADOW_POPOVER)),
    ("shadow-modal", super::TokenValue::Shadow(SHADOW_MODAL)),
    ("font-sans", super::TokenValue::Fonts(FONT_SANS)),
    ("font-mono", super::TokenValue::Fonts(FONT_MONO)),
    ("brand-gradient", super::TokenValue::Gradient(super::BRAND_GRADIENT)),
];
