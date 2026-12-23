//! Rules of `$SRC` `packages/ui-dom/src/styles/viewdocs.css` that the design file does not have: the app needed them
//! where the design shows a single state or no place at all. They are not in `RULES`, which mirrors the design.

use eframe::egui::{Color32, Pos2, Rect};

use super::{Decl, Font, Len, Paint, Rule};
use crate::theme::{ColorToken, RADIUS_PILL, Rgba, SHADOW_PAGE, STATUSBAR_H, Z_POPOVER, Z_TOAST};

/// `.vd-pop`: the panel under a trigger.
pub const VD_POP: Rule = Rule {
    selector: ".vd-pop",
    decls: &[Decl::Top(Len::Offset { percent: 100.0, px: 4.0 }), Decl::Right(Len::Px(0.0)), Decl::ZIndex(Z_POPOVER)],
};

/// `.vd-menu--select`: a menu of values is narrower than one of actions.
pub const VD_MENU_SELECT: Rule = Rule { selector: ".vd-menu--select", decls: &[Decl::MinWidth(Len::Px(120.0))] };

/// `.vd-menu__item.is-checked::after`: the dot of the chosen value.
pub const VD_MENU_ITEM_CHECKED_DOT: Rule = Rule {
    selector: ".vd-menu__item.is-checked::after",
    decls: &[
        Decl::MarginLeft(Len::Auto),
        Decl::Width(Len::Px(8.0)),
        Decl::Height(Len::Px(8.0)),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Token(ColorToken::Accent)),
    ],
};

/// `.vd-select[aria-expanded="true"]`: a trigger keeps its hover fill while its menu is open.
pub const VD_SELECT_EXPANDED: Rule = Rule {
    selector: ".vd-select[aria-expanded=\"true\"]",
    decls: &[Decl::Background(Paint::Token(ColorToken::Hover))],
};

/// `.vd-modal p.vd-modal__hint`: the small line under the detail box.
pub const VD_MODAL_HINT: Rule = Rule {
    selector: ".vd-modal p.vd-modal__hint",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
        Decl::Font(Font { italic: false, weight: 400, size: 12.0, line: 16.0, mono: false }),
    ],
};

/// `.vd-toastzone`: bottom right, above the status bar.
pub const VD_TOASTZONE: Rule = Rule {
    selector: ".vd-toastzone",
    decls: &[
        Decl::Right(Len::Px(16.0)),
        Decl::Bottom(Len::Px(STATUSBAR_H + 24.0)),
        Decl::Width(Len::Min { px: 380.0, percent: 100.0 }),
        Decl::Gap(8.0),
        Decl::ZIndex(Z_TOAST),
    ],
};

/// `.vd-btn[disabled]`
pub const VD_BTN_DISABLED: Rule = Rule { selector: ".vd-btn[disabled]", decls: &[Decl::Opacity(0.5)] };

/// `.vd-pagebox`: a page of the document, white in both themes.
pub const VD_PAGEBOX: Rule = Rule {
    selector: ".vd-pagebox",
    decls: &[Decl::Background(Paint::Token(ColorToken::Page)), Decl::Shadow(SHADOW_PAGE)],
};

/// `.vd-pagebox.is-pending::after`: the label while the pixels are missing.
pub const VD_PAGEBOX_PENDING: Rule = Rule {
    selector: ".vd-pagebox.is-pending::after",
    decls: &[
        Decl::Color(Paint::Literal(Rgba(0x8086_8BFF))),
        Decl::Font(Font { italic: false, weight: 400, size: 13.0, line: 20.0, mono: false }),
    ],
};

/// `.vd-pagebox.is-failed::after`
pub const VD_PAGEBOX_FAILED: Rule = Rule {
    selector: ".vd-pagebox.is-failed::after",
    decls: &[
        Decl::Color(Paint::Token(ColorToken::Danger)),
        Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false }),
    ],
};

/// `.vd-overlay .hit`: multiplied with the page, so the text under it stays dark.
pub const VD_OVERLAY_HIT: Rule = Rule {
    selector: ".vd-overlay .hit",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::Hit)),
        Decl::Opacity(0.6),
        Decl::Radius([2.0, 2.0, 2.0, 2.0]),
        Decl::Keyword("mix-blend-mode", "multiply"),
    ],
};

/// `.vd-overlay .cur`
pub const VD_OVERLAY_CUR: Rule = Rule {
    selector: ".vd-overlay .cur",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::HitCurrent)),
        Decl::Opacity(0.75),
        Decl::Radius([2.0, 2.0, 2.0, 2.0]),
        Decl::Keyword("mix-blend-mode", "multiply"),
    ],
};

/// `.vd-textlayer span::selection`: the light accent in both themes, as the page is white in both.
pub const VD_TEXT_SELECTION: Rule =
    Rule { selector: ".vd-textlayer span::selection", decls: &[Decl::Background(Paint::Literal(Rgba(0x2559_E866)))] };

/// `.vd-thumb__canvas`: the picture inside the box of a thumbnail.
pub const VD_THUMB_CANVAS: Rule = Rule {
    selector: ".vd-thumb__canvas",
    decls: &[Decl::Radius([2.0, 2.0, 2.0, 2.0]), Decl::Background(Paint::Token(ColorToken::Page))],
};

// Sizes that `$SRC` writes in the components instead of the stylesheet
/// Width of a thumbnail picture (`thumbnail-list.tsx`): a page, and a slide, which fills its column.
pub const THUMB_PAGE_WIDTH: f32 = 120.0;
pub const THUMB_SLIDE_WIDTH: f32 = 200.0;
/// Space between thumbnails, and around the list.
pub const THUMB_GAP: f32 = 8.0;
pub const THUMB_LIST_PADDING: f32 = 8.0;
/// The eye on a hidden slide: its size, and how far it is from the top right corner.
pub const THUMB_HIDDEN_ICON: f32 = 14.0;
pub const THUMB_HIDDEN_INSET: f32 = 4.0;
/// Around the part of a page in view that is tiled too, so a short scroll finds sharp tiles ready (`paged-viewer.tsx`).
pub const TILE_MARGIN: f64 = 128.0;
/// The tile plan follows the scroll place in steps of this many CSS px, so most of them change nothing.
pub const TILE_SCROLL_STEP: f64 = 128.0;
/// A page thinner than this many points counts as this wide, or its thumbnail would be endlessly high.
pub const MIN_PAGE_WIDTH_PT: f64 = 1.0;
/// The zoom factor of a frame without a zoom gesture.
pub const NO_ZOOM: f64 = 1.0;
/// All of a texture, and the tint that leaves it as it is.
pub const WHOLE_TEXTURE: Rect = Rect { min: Pos2::ZERO, max: Pos2::new(1.0, 1.0) };
pub const NO_TINT: Color32 = Color32::WHITE;
/// Ctrl+wheel: `egui`'s zoom per point of wheel travel. One notch is 40 points there and 100 CSS px in `$SRC`, which
/// zooms by `exp(0.0025)` per px.
pub const WHEEL_ZOOM_SPEED: f32 = 0.0025 * 100.0 / 40.0;
