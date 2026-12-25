//! Rules of `$SRC` `packages/ui-dom/src/styles/viewdocs.css` that the design file does not have: the app needed them
//! where the design shows a single state or no place at all. They are not in `RULES`, which mirrors the design.

use std::time::Duration;

use eframe::egui::{Color32, Pos2, Rect};

use super::{Decl, Font, Len, Line, LineStyle, Paint, Rule};
use crate::theme::{
    ColorToken, RADIUS_LG, RADIUS_MD, RADIUS_PILL, RADIUS_SM, RADIUS_XL, Rgba, SHADOW_MODAL, SHADOW_PAGE,
    SHADOW_POPOVER, STATUSBAR_H, Z_POPOVER, Z_TOAST,
};

/// A hairline, the edge of most boxes.
/// What a field says while it is empty: the grey of the browser, which v1.0 never changed, in both themes.
pub const PLACEHOLDER: Color32 = Color32::from_gray(0x75);

const HAIRLINE: Line = Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) };
/// The edge of fields.
const STRONG_LINE: Line = Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::BorderStrong) };

const fn sans(weight: u16, size: f32, line: f32) -> Font {
    Font { italic: false, weight, size, line, mono: false }
}

const fn muted() -> Decl {
    Decl::Color(Paint::Token(ColorToken::TextMuted))
}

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

/// `.vd-modal__file`: the name of the file in the detail box.
pub const VD_MODAL_FILE: Rule = Rule { selector: ".vd-modal__file", decls: &[Decl::FontWeight(500)] };

/// `.vd-modal__detail small`: the size of the file, at the right end of the box.
pub const VD_MODAL_DETAIL_SMALL: Rule = Rule {
    selector: ".vd-modal__detail small",
    decls: &[Decl::Color(Paint::Token(ColorToken::TextMuted)), Decl::Font(sans(400, 12.0, 16.0))],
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

/// The space around a sentence in the sidebar, which `$SRC` writes into the element (`word-screen.tsx`).
pub const VD_SIDEBAR_TEXT: Rule =
    Rule { selector: "p.vd-state__text[style]", decls: &[Decl::Padding([8.0, 8.0, 8.0, 8.0])] };

/// `.vd-thumb__canvas`: the picture inside the box of a thumbnail.
pub const VD_THUMB_CANVAS: Rule = Rule {
    selector: ".vd-thumb__canvas",
    decls: &[Decl::Radius([2.0, 2.0, 2.0, 2.0]), Decl::Background(Paint::Token(ColorToken::Page))],
};

// Bars

/// `.vd-topbar .vd-file`: a long name does not push the tools away.
pub const VD_TOPBAR_FILE: Rule =
    Rule { selector: ".vd-topbar .vd-file", decls: &[Decl::MaxWidth(Len::Min { px: 360.0, percent: 40.0 })] };

/// `.vd-topbar,.vd-search,.vd-banner` below 768 px: full width and flat.
pub const VD_BAR_PHONE: Rule = Rule {
    selector: ".vd-topbar,.vd-search,.vd-banner",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
        Decl::Border(None),
        Decl::BorderBottom(HAIRLINE),
        Decl::Radius([0.0, 0.0, 0.0, 0.0]),
        Decl::Shadow(&[]),
    ],
};

/// `.vd-topbar strong` of the home screen: the space that `viewer-app.tsx` writes on the name of the app. The browser
/// makes it bold; the heavier of our two weights stands for that.
pub const VD_HOME_NAME: Rule = Rule {
    selector: ".vd-topbar strong",
    decls: &[
        Decl::Padding([0.0, 8.0, 0.0, 8.0]),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(sans(700, 14.0, 20.0)),
    ],
};

/// `.vd-btn[data-testid=present-button]`: the numbers `top-bar.tsx` writes on the button.
pub const VD_PRESENT: Rule = Rule {
    selector: ".vd-btn[data-testid=present-button]",
    decls: &[Decl::Height(Len::Px(32.0)), Decl::Margin([Len::Px(0.0), Len::Px(4.0), Len::Px(0.0), Len::Px(4.0)])],
};

/// `.vd-search__suggest`: "Did you mean" next to "No results".
pub const VD_SEARCH_SUGGEST: Rule =
    Rule { selector: ".vd-search__suggest", decls: &[Decl::Gap(6.0), muted(), Decl::Font(sans(400, 13.0, 20.0))] };

/// `.vd-search__suggestion`
pub const VD_SEARCH_SUGGESTION: Rule = Rule {
    selector: ".vd-search__suggestion",
    decls: &[
        Decl::Height(Len::Px(24.0)),
        Decl::Padding([0.0, 8.0, 0.0, 8.0]),
        Decl::Border(Some(HAIRLINE)),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::Accent)),
        Decl::Font(sans(500, 13.0, 20.0)),
    ],
};

/// `.vd-search__suggestion:hover`
pub const VD_SEARCH_SUGGESTION_HOVER: Rule =
    Rule { selector: ".vd-search__suggestion:hover", decls: &[Decl::Background(Paint::Token(ColorToken::AccentTint))] };

/// `.vd-banner`: a strip under the top bar with one action.
pub const VD_BANNER: Rule = Rule {
    selector: ".vd-banner",
    decls: &[
        Decl::Gap(12.0),
        Decl::Margin([Len::Px(8.0), Len::Px(8.0), Len::Px(0.0), Len::Px(8.0)]),
        Decl::Padding([6.0, 12.0, 6.0, 12.0]),
        Decl::Background(Paint::Token(ColorToken::AccentTint)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Border(Some(HAIRLINE)),
        Decl::Radius([RADIUS_LG, RADIUS_LG, RADIUS_LG, RADIUS_LG]),
        Decl::Font(sans(400, 13.0, 20.0)),
    ],
};

/// `.vd-banner .vd-btn`
pub const VD_BANNER_BTN: Rule = Rule { selector: ".vd-banner .vd-btn", decls: &[Decl::Height(Len::Px(28.0))] };

/// `.vd-outline__filter`
pub const VD_OUTLINE_FILTER: Rule =
    Rule { selector: ".vd-outline__filter", decls: &[Decl::Padding([8.0, 8.0, 4.0, 8.0])] };

/// `.vd-outline__filterfield`
pub const VD_OUTLINE_FILTERFIELD: Rule = Rule {
    selector: ".vd-outline__filterfield",
    decls: &[
        Decl::Width(Len::Percent(100.0)),
        Decl::Height(Len::Px(30.0)),
        Decl::Padding([0.0, 10.0, 0.0, 10.0]),
        Decl::Border(Some(STRONG_LINE)),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(sans(400, 13.0, 20.0)),
    ],
};

/// `.vd-outline__filterfield:focus,.vd-recent__filter:focus`
pub const VD_FILTERFIELD_FOCUS: Rule = Rule {
    selector: ".vd-outline__filterfield:focus,.vd-recent__filter:focus",
    decls: &[Decl::BorderColor(Paint::Token(ColorToken::Accent))],
};

/// `.vd-recent__filter`
pub const VD_RECENT_FILTER: Rule = Rule {
    selector: ".vd-recent__filter",
    decls: &[
        Decl::Width(Len::Percent(100.0)),
        Decl::Height(Len::Px(30.0)),
        Decl::Padding([0.0, 10.0, 0.0, 10.0]),
        Decl::Border(Some(STRONG_LINE)),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(sans(400, 13.0, 20.0)),
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(4.0), Len::Px(0.0)]),
    ],
};

/// `.vd-doctab` below 768 px.
pub const VD_DOCTAB_PHONE: Rule = Rule {
    selector: ".vd-doctab",
    decls: &[Decl::Flex(super::Flex::Basis { grow: 0.0, shrink: 1.0, px: 140.0 }), Decl::MinWidth(Len::Px(80.0))],
};

/// `.vd-state__detail`
pub const VD_STATE_DETAIL: Rule = Rule {
    selector: ".vd-state__detail",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
        muted(),
        Decl::MaxWidth(Len::Px(420.0)),
    ],
};

/// `.vd-skeleton`: the page that stands there while a file opens.
pub const VD_SKELETON: Rule = Rule {
    selector: ".vd-skeleton",
    decls: &[
        Decl::Width(Len::Min { px: 560.0, percent: 80.0 }),
        Decl::Background(Paint::Token(ColorToken::Page)),
        Decl::Shadow(SHADOW_PAGE),
        Decl::Padding([48.0, 56.0, 48.0, 56.0]),
    ],
};

/// `.vd-sidebar.is-drawer`: over the canvas, full height and flat.
pub const VD_SIDEBAR_DRAWER: Rule = Rule {
    selector: ".vd-sidebar.is-drawer",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
        Decl::Border(None),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Radius([0.0, RADIUS_LG, RADIUS_LG, 0.0]),
        Decl::Shadow(SHADOW_MODAL),
    ],
};

// Dialogs

/// `.vd-modal--wide`: for lists and tables.
pub const VD_MODAL_WIDE: Rule = Rule { selector: ".vd-modal--wide", decls: &[Decl::Width(Len::Px(480.0))] };

/// `.vd-modal ul`
pub const VD_MODAL_UL: Rule = Rule {
    selector: ".vd-modal ul",
    decls: &[Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(16.0), Len::Px(0.0)]), Decl::PaddingLeft(20.0), muted()],
};

/// `.vd-modal dl`: two columns.
pub const VD_MODAL_DL: Rule = Rule {
    selector: ".vd-modal dl",
    decls: &[Decl::Gap(6.0), Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(16.0), Len::Px(0.0)])],
};

/// `.vd-modal dt`
pub const VD_MODAL_DT: Rule = Rule { selector: ".vd-modal dt", decls: &[muted()] };

/// `.vd-modal td`
pub const VD_MODAL_TD: Rule =
    Rule { selector: ".vd-modal td", decls: &[Decl::Padding([6.0, 0.0, 6.0, 0.0]), Decl::BorderBottom(HAIRLINE)] };

/// `.vd-modal kbd`
pub const VD_MODAL_KBD: Rule = Rule {
    selector: ".vd-modal kbd",
    decls: &[
        Decl::Font(sans(500, 12.0, 16.0)),
        Decl::Padding([2.0, 6.0, 2.0, 6.0]),
        Decl::Border(Some(STRONG_LINE)),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Background(Paint::Token(ColorToken::Sidebar)),
        muted(),
    ],
};

/// `.vd-recent[data-testid=open-files]`: the whole width of the dialog.
pub const VD_RECENT_IN_MODAL: Rule = Rule {
    selector: ".vd-recent[data-testid=open-files]",
    decls: &[Decl::Width(Len::Percent(100.0)), Decl::MarginTop(Len::Px(0.0))],
};

// Command palette

/// `.vd-palette`: a panel near the top of the window.
pub const VD_PALETTE: Rule = Rule {
    selector: ".vd-palette",
    decls: &[
        Decl::Width(Len::Min { px: 640.0, percent: 100.0 }),
        Decl::MaxHeight(Len::Px(560.0)),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Border(Some(HAIRLINE)),
        Decl::Radius([RADIUS_XL, RADIUS_XL, RADIUS_XL, RADIUS_XL]),
        Decl::Shadow(SHADOW_MODAL),
    ],
};

/// `.vd-palette__field`
pub const VD_PALETTE_FIELD: Rule = Rule {
    selector: ".vd-palette__field",
    decls: &[
        Decl::Gap(8.0),
        Decl::Padding([0.0, 16.0, 0.0, 16.0]),
        Decl::Height(Len::Px(52.0)),
        Decl::BorderBottom(HAIRLINE),
    ],
};

/// `.vd-palette__field .vd-icon`
pub const VD_PALETTE_FIELD_ICON: Rule = Rule { selector: ".vd-palette__field .vd-icon", decls: &[muted()] };

/// `.vd-palette__input`
pub const VD_PALETTE_INPUT: Rule = Rule {
    selector: ".vd-palette__input",
    decls: &[
        Decl::Height(Len::Px(36.0)),
        Decl::Border(None),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(sans(400, 16.0, 24.0)),
    ],
};

/// `.vd-palette__list`
pub const VD_PALETTE_LIST: Rule = Rule { selector: ".vd-palette__list", decls: &[Decl::Padding([4.0, 0.0, 4.0, 0.0])] };

/// `.vd-palette__label`
pub const VD_PALETTE_LABEL: Rule = Rule {
    selector: ".vd-palette__label",
    decls: &[Decl::Padding([8.0, 16.0, 4.0, 16.0]), Decl::Font(sans(500, 12.0, 16.0)), muted()],
};

/// `.vd-palette__row`
pub const VD_PALETTE_ROW: Rule =
    Rule { selector: ".vd-palette__row", decls: &[Decl::Gap(12.0), Decl::Padding([8.0, 16.0, 8.0, 16.0])] };

/// `.vd-palette__row.is-active`
pub const VD_PALETTE_ROW_IS_ACTIVE: Rule = Rule {
    selector: ".vd-palette__row.is-active",
    decls: &[Decl::Background(Paint::Token(ColorToken::AccentTint)), Decl::Color(Paint::Token(ColorToken::Accent))],
};

/// `.vd-palette__row .vd-icon`
pub const VD_PALETTE_ROW_ICON: Rule = Rule {
    selector: ".vd-palette__row .vd-icon",
    decls: &[Decl::Width(Len::Px(18.0)), Decl::Height(Len::Px(18.0)), Decl::MarginTop(Len::Px(2.0)), muted()],
};

/// `.vd-palette__title`
pub const VD_PALETTE_TITLE: Rule =
    Rule { selector: ".vd-palette__title", decls: &[Decl::Gap(8.0), Decl::Font(sans(400, 14.0, 20.0))] };

/// `.vd-palette__detail`
pub const VD_PALETTE_DETAIL: Rule =
    Rule { selector: ".vd-palette__detail", decls: &[muted(), Decl::Font(sans(400, 12.0, 16.0))] };

/// `.vd-palette__snippet`: two lines at most.
pub const VD_PALETTE_SNIPPET: Rule = Rule {
    selector: ".vd-palette__snippet",
    decls: &[Decl::MarginTop(Len::Px(2.0)), muted(), Decl::Font(sans(400, 13.0, 18.0))],
};

/// `.vd-palette__mark`
pub const VD_PALETTE_MARK: Rule = Rule {
    selector: ".vd-palette__mark",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::Hit)),
        Decl::Color(Paint::Token(ColorToken::HitInk)),
        Decl::Radius([2.0, 2.0, 2.0, 2.0]),
    ],
};

/// `.vd-palette__signals`
pub const VD_PALETTE_SIGNALS: Rule = Rule { selector: ".vd-palette__signals", decls: &[Decl::Gap(4.0)] };

/// `.vd-palette__badge`
pub const VD_PALETTE_BADGE: Rule = Rule {
    selector: ".vd-palette__badge",
    decls: &[
        Decl::Padding([0.0, 6.0, 0.0, 6.0]),
        Decl::Border(Some(HAIRLINE)),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        muted(),
        Decl::Font(sans(500, 11.0, 16.0)),
    ],
};

/// `.vd-palette__kbd`
pub const VD_PALETTE_KBD: Rule = Rule {
    selector: ".vd-palette__kbd",
    decls: &[
        Decl::Padding([0.0, 6.0, 0.0, 6.0]),
        Decl::Border(Some(HAIRLINE)),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        muted(),
        Decl::Font(sans(400, 12.0, 18.0)),
    ],
};

/// `.vd-palette__empty`
pub const VD_PALETTE_EMPTY: Rule = Rule {
    selector: ".vd-palette__empty",
    decls: &[Decl::Padding([24.0, 16.0, 24.0, 16.0]), muted(), Decl::Font(sans(400, 14.0, 20.0))],
};

/// `.vd-palette__more`
pub const VD_PALETTE_MORE: Rule = Rule {
    selector: ".vd-palette__more",
    decls: &[
        Decl::Margin([Len::Px(4.0), Len::Px(16.0), Len::Px(8.0), Len::Px(16.0)]),
        Decl::Height(Len::Px(32.0)),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Color(Paint::Token(ColorToken::Accent)),
        Decl::Font(sans(500, 13.0, 20.0)),
    ],
};

/// `.vd-palette__more:hover`
pub const VD_PALETTE_MORE_HOVER: Rule =
    Rule { selector: ".vd-palette__more:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-palette__foot`
pub const VD_PALETTE_FOOT: Rule = Rule {
    selector: ".vd-palette__foot",
    decls: &[
        Decl::Gap(12.0),
        Decl::Padding([8.0, 16.0, 8.0, 16.0]),
        Decl::BorderTop(HAIRLINE),
        muted(),
        Decl::Font(sans(400, 12.0, 16.0)),
    ],
};

/// `.vd-palette__status`
pub const VD_PALETTE_STATUS: Rule =
    Rule { selector: ".vd-palette__status", decls: &[Decl::Color(Paint::Token(ColorToken::Text))] };

/// `.vd-sheetnote`: the comment of a cell, next to the pointer.
pub const VD_SHEETNOTE: Rule = Rule {
    selector: ".vd-sheetnote",
    decls: &[
        Decl::MaxWidth(Len::Px(260.0)),
        Decl::Padding([8.0, 12.0, 8.0, 12.0]),
        // The colours of a tooltip
        Decl::Background(Paint::Token(ColorToken::Tooltip)),
        Decl::Color(Paint::Token(ColorToken::OnTooltip)),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Shadow(SHADOW_POPOVER),
        Decl::Font(sans(400, 12.0, 16.0)),
    ],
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
/// How far one press of an arrow key scrolls the pages, as in Chromium.
pub const ARROW_SCROLL: f32 = 40.0;
/// `scrollbar-gutter: stable`: the room of a scroll bar, which is there whether it shows or not, so that a fit to the width
/// does not change it. The bar in it, its distance from the edge and its colours are those of the pictures of v1.0.
pub const SCROLL_GUTTER: f32 = 15.0;
pub const SCROLL_BAR: f32 = 8.0;
pub const SCROLL_BAR_EDGE: f32 = 3.0;
/// The bar is fully there and has no track, whether the pointer is near it or not.
pub const SCROLL_BAR_OPACITY: f32 = 1.0;
pub const SCROLL_TRACK_OPACITY: f32 = 0.0;
/// Two widths closer than this are the same: one is reckoned in f64, the other comes from the window.
pub const SAME_WIDTH: f32 = 0.5;
/// A glide this near its end is over, in CSS px. Less than the 1.0 of `egui`, which must not go on unnoticed.
pub const GLIDE_END: f64 = 0.5;
pub const SCROLL_BAR_REST: Color32 = Color32::from_gray(193);
pub const SCROLL_BAR_HOVER: Color32 = Color32::from_gray(168);
pub const SCROLL_BAR_PRESSED: Color32 = Color32::from_gray(120);
/// The go-to popover stands so far below the upper edge of the body (its inline style in `$SRC` `bars.tsx`).
pub const GOTO_TOP: f32 = 8.0;
/// `.vd-pageind`: its distance from the lower edge of the page.
pub const PAGE_INDICATOR_BOTTOM: f32 = 16.0;
/// Icons inside text buttons, chips and rows: format icons and the button icons, the chevrons and closing crosses.
pub const ICON_INLINE: f32 = 16.0;
pub const ICON_SMALL: f32 = 14.0;
/// How far one click on an arrow moves the sheet tabs.
pub const SHEET_TABS_STEP: f32 = 160.0;
/// A dash of a dashed border, and the gap after it, in widths of the line, as Chromium draws them.
pub const DASH_WIDTHS: f32 = 2.0;
/// The space between two columns of the properties (`.vd-modal dl`), and where the bullet of a list stands.
pub const MODAL_DL_COLUMN_GAP: f32 = 16.0;
pub const MODAL_BULLET: f32 = 7.0;
/// Between a dialog and the edge of a low window, above and below it. What does not fit scrolls.
pub const MODAL_WINDOW_MARGIN: f32 = 24.0;
/// The palette: free space beside it, its distance from the top and its greatest height as parts of the window.
pub const PALETTE_WINDOW_MARGIN: f32 = 16.0;
pub const PALETTE_TOP: f32 = 0.12;
pub const PALETTE_HEIGHT: f32 = 0.7;
/// The space that a browser puts beside the text of a field without a rule of its own.
pub const BARE_FIELD_PADDING: f32 = 2.0;
/// Rows of an excerpt in the palette.
pub const PALETTE_SNIPPET_ROWS: usize = 2;
/// Height of a page for its width, for the page that stands there while a file opens.
pub const SKELETON_SHAPE: f32 = 11.0 / 8.5;
/// Height of a slide for its width.
pub const SLIDE_SHAPE: f32 = 9.0 / 16.0;
/// The strip at the lower edge of the open formula that changes its height when it is dragged.
pub const FORMULA_GRIP: f32 = 6.0;
/// Straight pieces the coloured part of the spinner is drawn with; more are not seen at 16 px.
pub const SPIN_ARC_STEPS: u8 = 12;
/// Milliseconds between two frames of a spinner: smooth enough, and far fewer than the display could show.
pub const SPIN_FRAME_MS: u32 = 33;
/// The coloured part of a spinner: one side of four.
pub const SPIN_PART: f32 = 0.25;
/// The window when it opens, and the smallest it can be made (ARCHITECTURE §9.1).
pub const WINDOW_SIZE: [f32; 2] = [1280.0, 860.0];
pub const WINDOW_MIN_SIZE: [f32; 2] = [480.0, 360.0];
/// A search hit is shown this part of the viewport below its top (`$SRC` `scrollTargetFor`).
pub const THIRDS: f64 = 3.0;
/// The grid (`sheet-painter.ts`), in CSS px at a zoom of 100 %: text stands so far from the sides of its cell, and so far from
/// its upper or lower edge when it is aligned there.
pub const CELL_TEXT_INSET: f64 = 3.0;
pub const CELL_TEXT_EDGE: f64 = 10.0;
/// What the width of a cell must have beyond its text.
pub const CELL_TEXT_ROOM: f64 = 4.0;
/// One step of indentation, and the line height of wrapped text.
pub const CELL_INDENT: f64 = 8.0;
pub const CELL_LINE: f64 = 15.0;
/// A cell without a style has this size in points, and a point has so many CSS px.
pub const CELL_FONT_PT: f64 = 11.0;
pub const CELL_PX_PER_PT: f64 = 96.0 / 72.0;
/// An underline stands so far below the middle of its text.
pub const CELL_UNDERLINE: f64 = 7.0;
/// Nothing is narrower than this: a length that comes out as nothing would vanish or divide by zero.
pub const LEAST_LENGTH: f64 = 1.0;
/// The borders of cells: hair and thin lines, and the thick, double and medium ones.
pub const BORDER_THIN: f64 = 1.0;
pub const BORDER_THICK: f64 = 2.0;
/// Data bars: their distance from the edges of the cell and their opacity.
pub const DATA_BAR_INSET: f64 = 2.0;
pub const DATA_BAR_OPACITY: f32 = 0.45;
/// Sparklines: their distance from the edges, the width of the line, and the gap between two columns.
pub const SPARKLINE_INSET: f64 = 3.0;
pub const SPARKLINE_WIDTH: f64 = 1.5;
pub const SPARKLINE_GAP: f64 = 2.0;
/// The wash over the selected cells, and the outline of the active one.
pub const SELECTION_OPACITY: f32 = 0.14;
pub const ACTIVE_OUTLINE: f64 = 2.0;
/// Letters and numbers of the headings.
pub const HEADING_FONT: f64 = 12.0;
/// Page Up and Page Down leave so many rows of the page before in view.
pub const PAGE_KEEP_ROWS: f64 = 2.0;
/// The note of a cell stands so far right of the pointer and below it.
pub const NOTE_OFFSET: f32 = 12.0;
/// The controls of the slide show hide after so long without a movement, and fade for so many milliseconds
/// (`slideshow-screen.tsx`, `.vd-showbar`).
pub const SHOW_IDLE: Duration = Duration::from_millis(2500);
pub const SHOW_FADE_MS: u32 = 150;
/// Audio on a slide is at least so high, or nobody could hit it (`slide-media.tsx`).
pub const MEDIA_MIN_HEIGHT: f32 = 32.0;

/// So much may be missing from a whole number of pixels.
pub const PIXEL_TOLERANCE: f64 = 1e-3;
