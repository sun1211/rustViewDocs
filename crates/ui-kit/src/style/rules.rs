//! The entries of the design stylesheet's `.vd-*` rules, written once from `docs/design/viewdocs-design-system.html`.
//! `[F-UI-17]` compares every one with that file; after a design change, edit the entry the test names.

use super::{Decl, Flex, Font, Len, Line, LineStyle, Paint, Rule, Transform};
use crate::theme::{
    CELLBAR_H, CONTROL, ICON, PROGRESS_H, RADIUS_LG, RADIUS_MD, RADIUS_PILL, RADIUS_SM, RADIUS_XL, RADIUS_XS,
    SEARCHBAR_H, SHADOW_CARD, SHADOW_MODAL, SHADOW_PAGE, SHADOW_POPOVER, SIDEBAR_W, SPACE_3, SPACE_4, SPACE_5, SPACE_6,
    STATUSBAR_H, TOPBAR_H, Z_BARS, Z_DRAWER, Z_MODAL, Z_POPOVER, Z_STICKY,
};
use crate::theme::{ColorToken, Rgba};

/// `.vd-icon`
pub const VD_ICON: Rule = Rule {
    selector: ".vd-icon",
    decls: &[
        Decl::Width(Len::Px(ICON)),
        Decl::Height(Len::Px(ICON)),
        Decl::Flex(Flex::None),
        Decl::Keyword("fill", "none"),
        Decl::Keyword("stroke", "currentColor"),
        Decl::StrokeWidth(1.5),
        Decl::Keyword("stroke-linecap", "round"),
        Decl::Keyword("stroke-linejoin", "round"),
    ],
};

/// `.vd-tipwrap`
pub const VD_TIPWRAP: Rule = Rule {
    selector: ".vd-tipwrap",
    decls: &[Decl::Keyword("position", "relative"), Decl::Keyword("display", "inline-flex")],
};

/// `.vd-tip`
pub const VD_TIP: Rule = Rule {
    selector: ".vd-tip",
    decls: &[
        Decl::Keyword("position", "absolute"),
        Decl::Top(Len::Offset { percent: 100.0, px: 6.0 }),
        Decl::Left(Len::Percent(50.0)),
        Decl::Transform(Transform::TranslateX(Len::Percent(-50.0))),
        Decl::Background(Paint::Token(ColorToken::Tooltip)),
        Decl::Color(Paint::Token(ColorToken::OnTooltip)),
        Decl::FontSize(12.0),
        Decl::LineHeight(16.0),
        Decl::Padding([4.0, 8.0, 4.0, 8.0]),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Keyword("white-space", "nowrap"),
        Decl::Opacity(0.0),
        Decl::Keyword("pointer-events", "none"),
        Decl::Transition { property: "opacity", ms: 100, delay_ms: 0 },
        Decl::ZIndex(Z_POPOVER),
        Decl::Shadow(SHADOW_POPOVER),
    ],
};

/// `.vd-tip kbd`
pub const VD_TIP_KBD: Rule =
    Rule { selector: ".vd-tip kbd", decls: &[Decl::FontInherit, Decl::Opacity(0.75), Decl::MarginLeft(Len::Px(6.0))] };

/// `.vd-tipwrap:hover .vd-tip`
pub const VD_TIPWRAP_HOVER_TIP: Rule =
    Rule { selector: ".vd-tipwrap:hover .vd-tip", decls: &[Decl::Opacity(1.0), Decl::TransitionDelayMs(500)] };

/// `.vd-tipwrap:focus-within .vd-tip`
pub const VD_TIPWRAP_FOCUS_WITHIN_TIP: Rule =
    Rule { selector: ".vd-tipwrap:focus-within .vd-tip", decls: &[Decl::Opacity(1.0), Decl::TransitionDelayMs(500)] };

/// `.vd-tip.is-shown`
pub const VD_TIP_IS_SHOWN: Rule =
    Rule { selector: ".vd-tip.is-shown", decls: &[Decl::Opacity(1.0), Decl::TransitionDelayMs(500)] };

/// `.vd-iconbtn`
pub const VD_ICONBTN: Rule = Rule {
    selector: ".vd-iconbtn",
    decls: &[
        Decl::Width(Len::Px(CONTROL)),
        Decl::Height(Len::Px(CONTROL)),
        Decl::Keyword("display", "inline-flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::Border(None),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Keyword("cursor", "pointer"),
        Decl::Padding([0.0, 0.0, 0.0, 0.0]),
        Decl::Transition { property: "background", ms: 100, delay_ms: 0 },
    ],
};

/// `.vd-iconbtn:hover`
pub const VD_ICONBTN_HOVER: Rule = Rule {
    selector: ".vd-iconbtn:hover",
    decls: &[Decl::Background(Paint::Token(ColorToken::Hover)), Decl::Color(Paint::Token(ColorToken::Text))],
};

/// `.vd-iconbtn:active`
pub const VD_ICONBTN_ACTIVE: Rule =
    Rule { selector: ".vd-iconbtn:active", decls: &[Decl::Background(Paint::Token(ColorToken::Pressed))] };

/// `.vd-iconbtn.is-active`
pub const VD_ICONBTN_IS_ACTIVE: Rule = Rule {
    selector: ".vd-iconbtn.is-active",
    decls: &[Decl::Background(Paint::Token(ColorToken::AccentTint)), Decl::Color(Paint::Token(ColorToken::Accent))],
};

/// `.vd-iconbtn[disabled]`
pub const VD_ICONBTN_DISABLED: Rule =
    Rule { selector: ".vd-iconbtn[disabled]", decls: &[Decl::Opacity(0.4), Decl::Keyword("cursor", "default")] };

/// `.vd-btn`
pub const VD_BTN: Rule = Rule {
    selector: ".vd-btn",
    decls: &[
        Decl::Keyword("display", "inline-flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::Gap(8.0),
        Decl::Height(Len::Px(36.0)),
        Decl::Padding([0.0, 18.0, 0.0, 18.0]),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false }),
        Decl::Keyword("cursor", "pointer"),
    ],
};

/// `.vd-btn:hover`
pub const VD_BTN_HOVER: Rule =
    Rule { selector: ".vd-btn:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-btn.is-primary`
pub const VD_BTN_IS_PRIMARY: Rule = Rule {
    selector: ".vd-btn.is-primary",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::Action)),
        Decl::BorderColor(Paint::Token(ColorToken::Action)),
        Decl::Color(Paint::Token(ColorToken::OnAction)),
    ],
};

/// `.vd-btn.is-primary:hover`
pub const VD_BTN_IS_PRIMARY_HOVER: Rule =
    Rule { selector: ".vd-btn.is-primary:hover", decls: &[Decl::Brightness(0.93)] };

/// `.vd-badge`
pub const VD_BADGE: Rule = Rule {
    selector: ".vd-badge",
    decls: &[
        Decl::Keyword("display", "inline-flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(4.0),
        Decl::Height(Len::Px(24.0)),
        Decl::Padding([0.0, 10.0, 0.0, 10.0]),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: false, weight: 500, size: 12.0, line: 16.0, mono: false }),
        Decl::Keyword("white-space", "nowrap"),
    ],
};

/// `.vd-file`
pub const VD_FILE: Rule = Rule {
    selector: ".vd-file",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(8.0),
        Decl::MinWidth(Len::Px(0.0)),
        Decl::Padding([0.0, 8.0, 0.0, 8.0]),
        Decl::Height(Len::Px(CONTROL)),
        Decl::Border(None),
        Decl::Background(Paint::Transparent),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false }),
        Decl::Keyword("cursor", "pointer"),
    ],
};

/// `.vd-file:hover`
pub const VD_FILE_HOVER: Rule =
    Rule { selector: ".vd-file:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-file__name`
pub const VD_FILE_NAME: Rule = Rule {
    selector: ".vd-file__name",
    decls: &[
        Decl::Keyword("overflow", "hidden"),
        Decl::Keyword("text-overflow", "ellipsis"),
        Decl::Keyword("white-space", "nowrap"),
    ],
};

/// `.vd-topbar`
pub const VD_TOPBAR: Rule = Rule {
    selector: ".vd-topbar",
    decls: &[
        Decl::Height(Len::Px(TOPBAR_H)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(4.0),
        Decl::Padding([0.0, 10.0, 0.0, 10.0]),
        Decl::Margin([Len::Px(8.0), Len::Px(8.0), Len::Px(0.0), Len::Px(8.0)]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_LG, RADIUS_LG, RADIUS_LG, RADIUS_LG]),
        Decl::Shadow(SHADOW_CARD),
        Decl::Keyword("position", "relative"),
        Decl::ZIndex(Z_BARS),
    ],
};

/// `.vd-topbar__spacer`
pub const VD_TOPBAR_SPACER: Rule = Rule { selector: ".vd-topbar__spacer", decls: &[Decl::Flex(Flex::Grow(1.0))] };

/// `.vd-sep`
pub const VD_SEP: Rule = Rule {
    selector: ".vd-sep",
    decls: &[
        Decl::Width(Len::Px(1.0)),
        Decl::Height(Len::Px(20.0)),
        Decl::Background(Paint::Token(ColorToken::Border)),
        Decl::Margin([Len::Px(0.0), Len::Px(4.0), Len::Px(0.0), Len::Px(4.0)]),
    ],
};

/// `.vd-pager`
pub const VD_PAGER: Rule = Rule {
    selector: ".vd-pager",
    decls: &[Decl::Keyword("display", "flex"), Decl::Keyword("align-items", "center"), Decl::Gap(2.0)],
};

/// `.vd-pageinput`
pub const VD_PAGEINPUT: Rule = Rule {
    selector: ".vd-pageinput",
    decls: &[
        Decl::Width(Len::Px(48.0)),
        Decl::Height(Len::Px(32.0)),
        Decl::Keyword("text-align", "center"),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::BorderStrong) })),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false }),
        Decl::Padding([0.0, 0.0, 0.0, 0.0]),
    ],
};

/// `.vd-pageinput.is-invalid`
pub const VD_PAGEINPUT_IS_INVALID: Rule = Rule {
    selector: ".vd-pageinput.is-invalid",
    decls: &[
        Decl::BorderColor(Paint::Token(ColorToken::Danger)),
        Decl::Animation { name: "vd-shake", ms: 150, repeats: false },
    ],
};

/// `.vd-pager__total`
pub const VD_PAGER_TOTAL: Rule = Rule {
    selector: ".vd-pager__total",
    decls: &[
        Decl::Keyword("white-space", "nowrap"),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: false, weight: 400, size: 13.0, line: 20.0, mono: false }),
        Decl::Margin([Len::Px(0.0), Len::Px(4.0), Len::Px(0.0), Len::Px(4.0)]),
    ],
};

/// `.vd-zoom`
pub const VD_ZOOM: Rule =
    Rule { selector: ".vd-zoom", decls: &[Decl::Keyword("display", "flex"), Decl::Keyword("align-items", "center")] };

/// `.vd-select`
pub const VD_SELECT: Rule = Rule {
    selector: ".vd-select",
    decls: &[
        Decl::Keyword("display", "inline-flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(4.0),
        Decl::Height(Len::Px(32.0)),
        Decl::Padding([0.0, 6.0, 0.0, 10.0]),
        Decl::Border(None),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false }),
        Decl::Keyword("cursor", "pointer"),
    ],
};

/// `.vd-select:hover`
pub const VD_SELECT_HOVER: Rule =
    Rule { selector: ".vd-select:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-select .vd-icon`
pub const VD_SELECT_ICON: Rule = Rule {
    selector: ".vd-select .vd-icon",
    decls: &[Decl::Width(Len::Px(16.0)), Decl::Height(Len::Px(16.0)), Decl::Color(Paint::Token(ColorToken::TextMuted))],
};

/// `.vd-menu`
pub const VD_MENU: Rule = Rule {
    selector: ".vd-menu",
    decls: &[
        Decl::MinWidth(Len::Px(248.0)),
        Decl::Padding([6.0, 6.0, 6.0, 6.0]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Shadow(SHADOW_POPOVER),
        Decl::ZIndex(Z_POPOVER),
    ],
};

/// `.vd-menu__item`
pub const VD_MENU_ITEM: Rule = Rule {
    selector: ".vd-menu__item",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(12.0),
        Decl::Width(Len::Percent(100.0)),
        Decl::Height(Len::Px(36.0)),
        Decl::Padding([0.0, 10.0, 0.0, 10.0]),
        Decl::Border(None),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 400, size: 14.0, line: 20.0, mono: false }),
        Decl::Keyword("text-align", "left"),
        Decl::Keyword("cursor", "pointer"),
    ],
};

/// `.vd-menu__item:hover`
pub const VD_MENU_ITEM_HOVER: Rule =
    Rule { selector: ".vd-menu__item:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-menu__item .vd-icon`
pub const VD_MENU_ITEM_ICON: Rule = Rule {
    selector: ".vd-menu__item .vd-icon",
    decls: &[Decl::Color(Paint::Token(ColorToken::TextMuted)), Decl::Width(Len::Px(18.0)), Decl::Height(Len::Px(18.0))],
};

/// `.vd-menu__item kbd`
pub const VD_MENU_ITEM_KBD: Rule = Rule {
    selector: ".vd-menu__item kbd",
    decls: &[
        Decl::MarginLeft(Len::Auto),
        Decl::Font(Font { italic: false, weight: 400, size: 12.0, line: 16.0, mono: false }),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
    ],
};

/// `.vd-menu__hint`
pub const VD_MENU_HINT: Rule = Rule {
    selector: ".vd-menu__hint",
    decls: &[
        Decl::MarginLeft(Len::Auto),
        Decl::Font(Font { italic: false, weight: 400, size: 12.0, line: 16.0, mono: false }),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
    ],
};

/// `.vd-menu__div`
pub const VD_MENU_DIV: Rule = Rule {
    selector: ".vd-menu__div",
    decls: &[
        Decl::Height(Len::Px(1.0)),
        Decl::Background(Paint::Token(ColorToken::Border)),
        Decl::Margin([Len::Px(6.0), Len::Px(4.0), Len::Px(6.0), Len::Px(4.0)]),
    ],
};

/// `.vd-shell`
pub const VD_SHELL: Rule = Rule {
    selector: ".vd-shell",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("flex-direction", "column"),
        Decl::Height(Len::Percent(100.0)),
        Decl::Background(Paint::Token(ColorToken::Canvas)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Keyword("overflow", "hidden"),
        Decl::Keyword("position", "relative"),
    ],
};

/// `.vd-shell__body`
pub const VD_SHELL_BODY: Rule = Rule {
    selector: ".vd-shell__body",
    decls: &[
        Decl::Flex(Flex::Grow(1.0)),
        Decl::Keyword("display", "flex"),
        Decl::MinHeight(Len::Px(0.0)),
        Decl::Keyword("position", "relative"),
    ],
};

/// `.vd-sidebar`
pub const VD_SIDEBAR: Rule = Rule {
    selector: ".vd-sidebar",
    decls: &[
        Decl::Width(Len::Px(SIDEBAR_W)),
        Decl::Flex(Flex::None),
        Decl::Margin([Len::Px(8.0), Len::Px(0.0), Len::Px(8.0), Len::Px(8.0)]),
        Decl::Background(Paint::Token(ColorToken::Sidebar)),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_LG, RADIUS_LG, RADIUS_LG, RADIUS_LG]),
        Decl::Keyword("overflow", "hidden"),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("flex-direction", "column"),
        Decl::MinHeight(Len::Px(0.0)),
    ],
};

/// `.vd-sidebar__tabs`
pub const VD_SIDEBAR_TABS: Rule = Rule {
    selector: ".vd-sidebar__tabs",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Gap(4.0),
        Decl::Margin([Len::Px(10.0), Len::Px(10.0), Len::Px(0.0), Len::Px(10.0)]),
        Decl::Padding([4.0, 4.0, 4.0, 4.0]),
        Decl::Background(Paint::Token(ColorToken::Hover)),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
    ],
};

/// `.vd-tab`
pub const VD_TAB: Rule = Rule {
    selector: ".vd-tab",
    decls: &[
        Decl::Flex(Flex::Grow(1.0)),
        Decl::Keyword("display", "inline-flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::Gap(6.0),
        Decl::Height(Len::Px(32.0)),
        Decl::Border(None),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false }),
        Decl::Keyword("cursor", "pointer"),
    ],
};

/// `.vd-tab .vd-icon`
pub const VD_TAB_ICON: Rule =
    Rule { selector: ".vd-tab .vd-icon", decls: &[Decl::Width(Len::Px(18.0)), Decl::Height(Len::Px(18.0))] };

/// `.vd-tab:hover`
pub const VD_TAB_HOVER: Rule =
    Rule { selector: ".vd-tab:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-tab.is-active`
pub const VD_TAB_IS_ACTIVE: Rule = Rule {
    selector: ".vd-tab.is-active",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Color(Paint::Token(ColorToken::Accent)),
        Decl::Shadow(SHADOW_CARD),
    ],
};

/// `.vd-sidebar__scroll`
pub const VD_SIDEBAR_SCROLL: Rule = Rule {
    selector: ".vd-sidebar__scroll",
    decls: &[Decl::Flex(Flex::Grow(1.0)), Decl::Keyword("overflow", "auto"), Decl::Padding([8.0, 8.0, 8.0, 8.0])],
};

/// `.vd-canvas`
pub const VD_CANVAS: Rule = Rule {
    selector: ".vd-canvas",
    decls: &[
        Decl::Flex(Flex::Grow(1.0)),
        Decl::MinWidth(Len::Px(0.0)),
        Decl::Background(Paint::Token(ColorToken::Canvas)),
        Decl::Keyword("overflow", "auto"),
        Decl::Keyword("position", "relative"),
    ],
};

/// `.vd-pages`
pub const VD_PAGES: Rule = Rule {
    selector: ".vd-pages",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("flex-direction", "column"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(SPACE_4),
        Decl::Padding([SPACE_5, SPACE_5, SPACE_5, SPACE_5]),
    ],
};

/// `.vd-statusbar`
pub const VD_STATUSBAR: Rule = Rule {
    selector: ".vd-statusbar",
    decls: &[
        Decl::Height(Len::Px(STATUSBAR_H)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(16.0),
        Decl::Padding([0.0, 14.0, 0.0, 14.0]),
        Decl::Margin([Len::Px(0.0), Len::Px(8.0), Len::Px(8.0), Len::Px(8.0)]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: false, weight: 400, size: 12.0, line: 16.0, mono: false }),
        Decl::Keyword("font-variant-numeric", "tabular-nums"),
    ],
};

/// `.vd-statusbar__spacer`
pub const VD_STATUSBAR_SPACER: Rule = Rule { selector: ".vd-statusbar__spacer", decls: &[Decl::Flex(Flex::Grow(1.0))] };

/// `.vd-thumbs`
pub const VD_THUMBS: Rule = Rule {
    selector: ".vd-thumbs",
    decls: &[Decl::Keyword("display", "flex"), Decl::Keyword("flex-direction", "column"), Decl::Gap(8.0)],
};

/// `.vd-thumb`
pub const VD_THUMB: Rule = Rule {
    selector: ".vd-thumb",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("flex-direction", "column"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(4.0),
        Decl::Padding([6.0, 6.0, 6.0, 6.0]),
        Decl::Border(None),
        Decl::Background(Paint::Transparent),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Keyword("cursor", "pointer"),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: false, weight: 500, size: 12.0, line: 16.0, mono: false }),
    ],
};

/// `.vd-thumb:hover`
pub const VD_THUMB_HOVER: Rule =
    Rule { selector: ".vd-thumb:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-thumb__img`
pub const VD_THUMB_IMG: Rule = Rule {
    selector: ".vd-thumb__img",
    decls: &[
        Decl::Width(Len::Percent(100.0)),
        Decl::Background(Paint::Token(ColorToken::Page)),
        Decl::Shadow(SHADOW_PAGE),
        Decl::Radius([RADIUS_XS, RADIUS_XS, RADIUS_XS, RADIUS_XS]),
        Decl::Padding([8.0, 8.0, 8.0, 8.0]),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("flex-direction", "column"),
        Decl::Gap(3.0),
        Decl::Keyword("overflow", "hidden"),
    ],
};

/// `.vd-thumb__img i`
pub const VD_THUMB_IMG_I: Rule = Rule {
    selector: ".vd-thumb__img i",
    decls: &[
        Decl::Keyword("display", "block"),
        Decl::Height(Len::Px(3.0)),
        Decl::Radius([2.0, 2.0, 2.0, 2.0]),
        Decl::Background(Paint::Literal(Rgba(0xC9CC_D1FF))),
    ],
};

/// `.vd-thumb__img i.h`
pub const VD_THUMB_IMG_I_H: Rule = Rule {
    selector: ".vd-thumb__img i.h",
    decls: &[
        Decl::Height(Len::Px(5.0)),
        Decl::Width(Len::Percent(50.0)),
        Decl::Background(Paint::Literal(Rgba(0x8086_8BFF))),
    ],
};

/// `.vd-thumb.is-active`
pub const VD_THUMB_IS_ACTIVE: Rule = Rule {
    selector: ".vd-thumb.is-active",
    decls: &[Decl::Background(Paint::Token(ColorToken::AccentTint)), Decl::Color(Paint::Token(ColorToken::Accent))],
};

/// `.vd-thumb.is-active .vd-thumb__img`
pub const VD_THUMB_IS_ACTIVE_THUMB_IMG: Rule = Rule {
    selector: ".vd-thumb.is-active .vd-thumb__img",
    decls: &[
        Decl::Outline(Line { width: 2.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Accent) }),
        Decl::OutlineOffset(1.0),
    ],
};

/// `.vd-thumb--page .vd-thumb__img`
pub const VD_THUMB_PAGE_THUMB_IMG: Rule = Rule {
    selector: ".vd-thumb--page .vd-thumb__img",
    decls: &[Decl::AspectRatio(8.5, 11.0), Decl::Width(Len::Px(120.0))],
};

/// `.vd-thumb--slide .vd-thumb__img`
pub const VD_THUMB_SLIDE_THUMB_IMG: Rule =
    Rule { selector: ".vd-thumb--slide .vd-thumb__img", decls: &[Decl::AspectRatio(16.0, 9.0)] };

/// `.vd-outline`
pub const VD_OUTLINE: Rule = Rule {
    selector: ".vd-outline",
    decls: &[Decl::Keyword("display", "flex"), Decl::Keyword("flex-direction", "column")],
};

/// `.vd-outline__row`
pub const VD_OUTLINE_ROW: Rule = Rule {
    selector: ".vd-outline__row",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(4.0),
        Decl::MinHeight(Len::Px(32.0)),
        Decl::Padding([0.0, 8.0, 0.0, 8.0]),
        Decl::Border(None),
        Decl::Background(Paint::Transparent),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 400, size: 14.0, line: 20.0, mono: false }),
        Decl::Keyword("text-align", "left"),
        Decl::Keyword("cursor", "pointer"),
        Decl::Width(Len::Percent(100.0)),
    ],
};

/// `.vd-outline__row:hover`
pub const VD_OUTLINE_ROW_HOVER: Rule =
    Rule { selector: ".vd-outline__row:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-outline__row.is-active`
pub const VD_OUTLINE_ROW_IS_ACTIVE: Rule = Rule {
    selector: ".vd-outline__row.is-active",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::AccentTint)),
        Decl::Color(Paint::Token(ColorToken::Accent)),
        Decl::FontWeight(500),
    ],
};

/// `.vd-outline__row .vd-icon`
pub const VD_OUTLINE_ROW_ICON: Rule = Rule {
    selector: ".vd-outline__row .vd-icon",
    decls: &[Decl::Width(Len::Px(16.0)), Decl::Height(Len::Px(16.0)), Decl::Color(Paint::Token(ColorToken::TextMuted))],
};

/// `.vd-outline__lvl2`
pub const VD_OUTLINE_LVL2: Rule = Rule { selector: ".vd-outline__lvl2", decls: &[Decl::PaddingLeft(24.0)] };

/// `.vd-outline__lvl3`
pub const VD_OUTLINE_LVL3: Rule = Rule { selector: ".vd-outline__lvl3", decls: &[Decl::PaddingLeft(40.0)] };

/// `.vd-sheetrow`
pub const VD_SHEETROW: Rule = Rule {
    selector: ".vd-sheetrow",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(8.0),
        Decl::Height(Len::Px(32.0)),
        Decl::Padding([0.0, 8.0, 0.0, 8.0]),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 400, size: 14.0, line: 20.0, mono: false }),
    ],
};

/// `.vd-sheetrow.is-active`
pub const VD_SHEETROW_IS_ACTIVE: Rule = Rule {
    selector: ".vd-sheetrow.is-active",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::AccentTint)),
        Decl::Color(Paint::Token(ColorToken::Accent)),
        Decl::FontWeight(500),
    ],
};

/// `.vd-sheetrow.is-hidden`
pub const VD_SHEETROW_IS_HIDDEN: Rule = Rule {
    selector: ".vd-sheetrow.is-hidden",
    decls: &[Decl::Color(Paint::Token(ColorToken::TextMuted)), Decl::Keyword("font-style", "italic")],
};

/// `.vd-sheetrow .vd-icon`
pub const VD_SHEETROW_ICON: Rule =
    Rule { selector: ".vd-sheetrow .vd-icon", decls: &[Decl::Width(Len::Px(16.0)), Decl::Height(Len::Px(16.0))] };

/// `.vd-paper`
pub const VD_PAPER: Rule = Rule {
    selector: ".vd-paper",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::Page)),
        Decl::Color(Paint::Token(ColorToken::PageInk)),
        Decl::Shadow(SHADOW_PAGE),
        Decl::Width(Len::Px(560.0)),
        Decl::AspectRatio(8.5, 11.0),
        Decl::Padding([48.0, 56.0, 48.0, 56.0]),
        Decl::Keyword("overflow", "hidden"),
        Decl::Flex(Flex::None),
    ],
};

/// `.vd-paper h4`
pub const VD_PAPER_H4: Rule = Rule {
    selector: ".vd-paper h4",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(12.0), Len::Px(0.0)]),
        Decl::Font(Font { italic: false, weight: 600, size: 20.0, line: 28.0, mono: false }),
    ],
};

/// `.vd-paper p`
pub const VD_PAPER_P: Rule = Rule {
    selector: ".vd-paper p",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(10.0), Len::Px(0.0)]),
        Decl::Font(Font { italic: false, weight: 400, size: 13.0, line: 20.0, mono: false }),
        Decl::Color(Paint::Literal(Rgba(0x3C40_43FF))),
    ],
};

/// `.vd-paper mark.hit`
pub const VD_PAPER_MARK_HIT: Rule = Rule {
    selector: ".vd-paper mark.hit",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::Hit)),
        Decl::Color(Paint::Token(ColorToken::HitInk)),
        Decl::Radius([2.0, 2.0, 2.0, 2.0]),
    ],
};

/// `.vd-paper mark.cur`
pub const VD_PAPER_MARK_CUR: Rule = Rule {
    selector: ".vd-paper mark.cur",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::HitCurrent)),
        Decl::Color(Paint::Token(ColorToken::HitInk)),
        Decl::Radius([2.0, 2.0, 2.0, 2.0]),
    ],
};

/// `.vd-skel i`
pub const VD_SKEL_I: Rule = Rule {
    selector: ".vd-skel i",
    decls: &[
        Decl::Keyword("display", "block"),
        Decl::Height(Len::Px(10.0)),
        Decl::Radius([2.0, 2.0, 2.0, 2.0]),
        Decl::Background(Paint::Literal(Rgba(0xE8EA_EDFF))),
        Decl::MarginBottom(Len::Px(10.0)),
    ],
};

/// `.vd-skel i.h`
pub const VD_SKEL_I_H: Rule = Rule {
    selector: ".vd-skel i.h",
    decls: &[Decl::Height(Len::Px(18.0)), Decl::Width(Len::Percent(40.0)), Decl::MarginBottom(Len::Px(16.0))],
};

/// `.vd-skel i.s`
pub const VD_SKEL_I_S: Rule = Rule { selector: ".vd-skel i.s", decls: &[Decl::Width(Len::Percent(70.0))] };

/// `.vd-slide`
pub const VD_SLIDE: Rule = Rule {
    selector: ".vd-slide",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::Page)),
        Decl::Color(Paint::Token(ColorToken::PageInk)),
        Decl::Shadow(SHADOW_PAGE),
        Decl::AspectRatio(16.0, 9.0),
        Decl::Width(Len::Px(640.0)),
        Decl::Padding([40.0, 48.0, 40.0, 48.0]),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("flex-direction", "column"),
        Decl::Keyword("justify-content", "center"),
        Decl::Gap(12.0),
        Decl::Flex(Flex::None),
    ],
};

/// `.vd-slide h4`
pub const VD_SLIDE_H4: Rule = Rule {
    selector: ".vd-slide h4",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
        Decl::Font(Font { italic: false, weight: 600, size: 32.0, line: 40.0, mono: false }),
    ],
};

/// `.vd-slide p`
pub const VD_SLIDE_P: Rule = Rule {
    selector: ".vd-slide p",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
        Decl::Font(Font { italic: false, weight: 400, size: 16.0, line: 24.0, mono: false }),
        Decl::Color(Paint::Literal(Rgba(0x3C40_43FF))),
    ],
};

/// `.vd-search`
pub const VD_SEARCH: Rule = Rule {
    selector: ".vd-search",
    decls: &[
        Decl::Height(Len::Px(SEARCHBAR_H)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(8.0),
        Decl::Padding([0.0, 12.0, 0.0, 12.0]),
        Decl::Margin([Len::Px(8.0), Len::Px(8.0), Len::Px(0.0), Len::Px(8.0)]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_LG, RADIUS_LG, RADIUS_LG, RADIUS_LG]),
        Decl::Shadow(SHADOW_CARD),
        Decl::ZIndex(Z_BARS),
    ],
};

/// `.vd-search .vd-icon`
pub const VD_SEARCH_ICON: Rule =
    Rule { selector: ".vd-search .vd-icon", decls: &[Decl::Color(Paint::Token(ColorToken::TextMuted))] };

/// `.vd-search__field`
pub const VD_SEARCH_FIELD: Rule = Rule {
    selector: ".vd-search__field",
    decls: &[
        Decl::Flex(Flex::Basis { grow: 0.0, shrink: 1.0, px: 320.0 }),
        Decl::Height(Len::Px(34.0)),
        Decl::Padding([0.0, 14.0, 0.0, 14.0]),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Token(ColorToken::Sidebar)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 400, size: 14.0, line: 20.0, mono: false }),
    ],
};

/// `.vd-search__field:focus`
pub const VD_SEARCH_FIELD_FOCUS: Rule = Rule {
    selector: ".vd-search__field:focus",
    decls: &[
        Decl::Outline(Line { width: 2.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Accent) }),
        Decl::BorderColor(Paint::Token(ColorToken::Accent)),
    ],
};

/// `.vd-search__count`
pub const VD_SEARCH_COUNT: Rule = Rule {
    selector: ".vd-search__count",
    decls: &[
        Decl::Font(Font { italic: false, weight: 400, size: 13.0, line: 20.0, mono: false }),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::MinWidth(Len::Px(64.0)),
    ],
};

/// `.vd-search__count.is-none`
pub const VD_SEARCH_COUNT_IS_NONE: Rule = Rule {
    selector: ".vd-search__count.is-none",
    decls: &[Decl::Color(Paint::Token(ColorToken::Danger)), Decl::FontWeight(500)],
};

/// `.vd-check`
pub const VD_CHECK: Rule = Rule {
    selector: ".vd-check",
    decls: &[
        Decl::Keyword("display", "inline-flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(6.0),
        Decl::Font(Font { italic: false, weight: 400, size: 13.0, line: 20.0, mono: false }),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Keyword("cursor", "pointer"),
    ],
};

/// `.vd-check input`
pub const VD_CHECK_INPUT: Rule = Rule {
    selector: ".vd-check input",
    decls: &[
        Decl::Width(Len::Px(16.0)),
        Decl::Height(Len::Px(16.0)),
        Decl::AccentColor(Paint::Token(ColorToken::Accent)),
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
    ],
};

/// `.vd-popover`
pub const VD_POPOVER: Rule = Rule {
    selector: ".vd-popover",
    decls: &[
        Decl::Width(Len::Px(232.0)),
        Decl::Padding([14.0, 14.0, 14.0, 14.0]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Shadow(SHADOW_POPOVER),
        Decl::Color(Paint::Token(ColorToken::Text)),
    ],
};

/// `.vd-popover__title`
pub const VD_POPOVER_TITLE: Rule = Rule {
    selector: ".vd-popover__title",
    decls: &[
        Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false }),
        Decl::MarginBottom(Len::Px(8.0)),
    ],
};

/// `.vd-popover__row`
pub const VD_POPOVER_ROW: Rule =
    Rule { selector: ".vd-popover__row", decls: &[Decl::Keyword("display", "flex"), Decl::Gap(8.0)] };

/// `.vd-popover__row input`
pub const VD_POPOVER_ROW_INPUT: Rule = Rule {
    selector: ".vd-popover__row input",
    decls: &[
        Decl::Flex(Flex::Grow(1.0)),
        Decl::MinWidth(Len::Px(0.0)),
        Decl::Height(Len::Px(32.0)),
        Decl::Padding([0.0, 10.0, 0.0, 10.0]),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::BorderStrong) })),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 400, size: 14.0, line: 20.0, mono: false }),
    ],
};

/// `.vd-cellbar`
pub const VD_CELLBAR: Rule = Rule {
    selector: ".vd-cellbar",
    decls: &[
        Decl::Height(Len::Px(CELLBAR_H)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(8.0),
        Decl::Padding([0.0, 8.0, 0.0, 8.0]),
        Decl::Background(Paint::Token(ColorToken::Sidebar)),
        Decl::BorderBottom(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) }),
    ],
};

/// `.vd-cellbar__addr`
pub const VD_CELLBAR_ADDR: Rule = Rule {
    selector: ".vd-cellbar__addr",
    decls: &[
        Decl::Keyword("display", "inline-flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(4.0),
        Decl::Width(Len::Px(88.0)),
        Decl::Height(Len::Px(24.0)),
        Decl::Padding([0.0, 8.0, 0.0, 8.0]),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::BorderStrong) })),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 400, size: 13.0, line: 20.0, mono: true }),
    ],
};

/// `.vd-cellbar__fx`
pub const VD_CELLBAR_FX: Rule = Rule {
    selector: ".vd-cellbar__fx",
    decls: &[
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: true, weight: 600, size: 13.0, line: 20.0, mono: false }),
    ],
};

/// `.vd-cellbar__formula`
pub const VD_CELLBAR_FORMULA: Rule = Rule {
    selector: ".vd-cellbar__formula",
    decls: &[
        Decl::Flex(Flex::Grow(1.0)),
        Decl::MinWidth(Len::Px(0.0)),
        Decl::Height(Len::Px(24.0)),
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
        Decl::Padding([1.0, 8.0, 1.0, 8.0]),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Background(Paint::Token(ColorToken::Sidebar)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 400, size: 13.0, line: 20.0, mono: true }),
        Decl::Keyword("resize", "none"),
        Decl::Keyword("overflow", "auto"),
        Decl::Keyword("white-space", "pre"),
        Decl::Keyword("scrollbar-width", "none"),
    ],
};

/// `.vd-cellbar__formula::-webkit-scrollbar`
pub const VD_CELLBAR_FORMULA_SCROLLBAR: Rule =
    Rule { selector: ".vd-cellbar__formula::-webkit-scrollbar", decls: &[Decl::Keyword("display", "none")] };

/// `.vd-cellbar__toggle`
pub const VD_CELLBAR_TOGGLE: Rule = Rule {
    selector: ".vd-cellbar__toggle",
    decls: &[
        Decl::Keyword("display", "inline-flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::Flex(Flex::None),
        Decl::Width(Len::Px(24.0)),
        Decl::Height(Len::Px(24.0)),
        Decl::Padding([0.0, 0.0, 0.0, 0.0]),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Transparent })),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
    ],
};

/// `.vd-cellbar__toggle:hover`
pub const VD_CELLBAR_TOGGLE_HOVER: Rule = Rule {
    selector: ".vd-cellbar__toggle:hover",
    decls: &[Decl::Background(Paint::Token(ColorToken::Hover)), Decl::Color(Paint::Token(ColorToken::Text))],
};

/// `.vd-cellbar.is-open`
pub const VD_CELLBAR_IS_OPEN: Rule = Rule {
    selector: ".vd-cellbar.is-open",
    decls: &[
        Decl::Height(Len::Auto),
        Decl::MinHeight(Len::Px(CELLBAR_H)),
        Decl::Keyword("align-items", "flex-start"),
        Decl::PaddingTop(4.0),
        Decl::PaddingBottom(4.0),
    ],
};

/// `.vd-cellbar.is-open .vd-cellbar__fx`
pub const VD_CELLBAR_IS_OPEN_CELLBAR_FX: Rule =
    Rule { selector: ".vd-cellbar.is-open .vd-cellbar__fx", decls: &[Decl::LineHeight(24.0)] };

/// `.vd-cellbar.is-open .vd-cellbar__ro`
pub const VD_CELLBAR_IS_OPEN_CELLBAR_RO: Rule =
    Rule { selector: ".vd-cellbar.is-open .vd-cellbar__ro", decls: &[Decl::LineHeight(24.0)] };

/// `.vd-cellbar.is-open .vd-cellbar__formula`
pub const VD_CELLBAR_IS_OPEN_CELLBAR_FORMULA: Rule = Rule {
    selector: ".vd-cellbar.is-open .vd-cellbar__formula",
    decls: &[
        Decl::Height(Len::Px(96.0)),
        Decl::Keyword("white-space", "pre-wrap"),
        Decl::Keyword("overflow-wrap", "anywhere"),
        Decl::Keyword("resize", "vertical"),
        Decl::Keyword("scrollbar-width", "thin"),
    ],
};

/// `.vd-cellbar.is-open .vd-cellbar__formula::-webkit-scrollbar`
pub const VD_CELLBAR_IS_OPEN_CELLBAR_FORMULA_SCROLLBAR: Rule = Rule {
    selector: ".vd-cellbar.is-open .vd-cellbar__formula::-webkit-scrollbar",
    decls: &[Decl::Keyword("display", "block")],
};

/// `.vd-cellbar__ro`
pub const VD_CELLBAR_RO: Rule = Rule {
    selector: ".vd-cellbar__ro",
    decls: &[
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: false, weight: 400, size: 12.0, line: 16.0, mono: false }),
    ],
};

/// `.vd-grid`
pub const VD_GRID: Rule = Rule {
    selector: ".vd-grid",
    decls: &[
        Decl::Keyword("border-collapse", "separate"),
        Decl::BorderSpacing(0.0),
        Decl::Background(Paint::Token(ColorToken::Page)),
        Decl::Font(Font { italic: false, weight: 400, size: 13.0, line: 20.0, mono: false }),
        Decl::Color(Paint::Token(ColorToken::PageInk)),
    ],
};

/// `.vd-grid th`
pub const VD_GRID_TH: Rule = Rule {
    selector: ".vd-grid th",
    decls: &[
        Decl::Keyword("position", "sticky"),
        Decl::Top(Len::Px(0.0)),
        Decl::ZIndex(Z_STICKY),
        Decl::Background(Paint::Token(ColorToken::Sidebar)),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::FontWeight(500),
        Decl::FontSize(12.0),
        Decl::BorderRight(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) }),
        Decl::BorderBottom(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) }),
        Decl::Height(Len::Px(24.0)),
        Decl::Padding([0.0, 8.0, 0.0, 8.0]),
        Decl::MinWidth(Len::Px(96.0)),
    ],
};

/// `.vd-grid th.rh`
pub const VD_GRID_TH_RH: Rule = Rule {
    selector: ".vd-grid th.rh",
    decls: &[Decl::Left(Len::Px(0.0)), Decl::MinWidth(Len::Px(40.0)), Decl::ZIndex(11)],
};

/// `.vd-grid th.is-sel`
pub const VD_GRID_TH_IS_SEL: Rule = Rule {
    selector: ".vd-grid th.is-sel",
    decls: &[Decl::Background(Paint::Token(ColorToken::AccentTint)), Decl::Color(Paint::Token(ColorToken::Accent))],
};

/// `.vd-grid td.rowh.is-sel`
pub const VD_GRID_TD_ROWH_IS_SEL: Rule = Rule {
    selector: ".vd-grid td.rowh.is-sel",
    decls: &[Decl::Background(Paint::Token(ColorToken::AccentTint)), Decl::Color(Paint::Token(ColorToken::Accent))],
};

/// `.vd-grid td`
pub const VD_GRID_TD: Rule = Rule {
    selector: ".vd-grid td",
    decls: &[
        Decl::Height(Len::Px(24.0)),
        Decl::Padding([0.0, 8.0, 0.0, 8.0]),
        Decl::BorderRight(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Gridline) }),
        Decl::BorderBottom(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Gridline) }),
        Decl::Keyword("white-space", "nowrap"),
    ],
};

/// `.vd-grid td.rowh`
pub const VD_GRID_TD_ROWH: Rule = Rule {
    selector: ".vd-grid td.rowh",
    decls: &[
        Decl::Keyword("position", "sticky"),
        Decl::Left(Len::Px(0.0)),
        Decl::Background(Paint::Token(ColorToken::Sidebar)),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::FontSize(12.0),
        Decl::Keyword("text-align", "center"),
        Decl::BorderRight(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) }),
    ],
};

/// `.vd-grid td.num`
pub const VD_GRID_TD_NUM: Rule = Rule { selector: ".vd-grid td.num", decls: &[Decl::Keyword("text-align", "right")] };

/// `.vd-grid td.frozen`
pub const VD_GRID_TD_FROZEN: Rule = Rule {
    selector: ".vd-grid td.frozen",
    decls: &[Decl::FontWeight(600), Decl::Background(Paint::Token(ColorToken::Page))],
};

/// `.vd-grid td.in-range`
pub const VD_GRID_TD_IN_RANGE: Rule = Rule {
    selector: ".vd-grid td.in-range",
    decls: &[Decl::Background(Paint::Token(ColorToken::AccentTint)), Decl::Color(Paint::Token(ColorToken::Text))],
};

/// `.vd-grid td.is-cell`
pub const VD_GRID_TD_IS_CELL: Rule = Rule {
    selector: ".vd-grid td.is-cell",
    decls: &[
        Decl::Outline(Line { width: 2.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Accent) }),
        Decl::OutlineOffset(-2.0),
    ],
};

/// `.vd-grid.no-lines td`
pub const VD_GRID_NO_LINES_TD: Rule = Rule {
    selector: ".vd-grid.no-lines td",
    decls: &[Decl::BorderRightColor(Paint::Transparent), Decl::BorderBottomColor(Paint::Transparent)],
};

/// `.vd-sheettabs`
pub const VD_SHEETTABS: Rule = Rule {
    selector: ".vd-sheettabs",
    decls: &[
        Decl::Height(Len::Px(CELLBAR_H)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(4.0),
        Decl::Padding([0.0, 8.0, 0.0, 8.0]),
        Decl::Background(Paint::Token(ColorToken::Sidebar)),
        Decl::BorderTop(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) }),
    ],
};

/// `.vd-sheettabs__list`
pub const VD_SHEETTABS_LIST: Rule = Rule {
    selector: ".vd-sheettabs__list",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Gap(2.0),
        Decl::Keyword("overflow-x", "auto"),
        Decl::Flex(Flex::Grow(1.0)),
        Decl::MinWidth(Len::Px(0.0)),
    ],
};

/// `.vd-sheettab`
pub const VD_SHEETTAB: Rule = Rule {
    selector: ".vd-sheettab",
    decls: &[
        Decl::Height(Len::Px(30.0)),
        Decl::Padding([0.0, 14.0, 0.0, 14.0]),
        Decl::Border(None),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false }),
        Decl::Keyword("cursor", "pointer"),
        Decl::Keyword("white-space", "nowrap"),
    ],
};

/// `.vd-sheettab:hover`
pub const VD_SHEETTAB_HOVER: Rule =
    Rule { selector: ".vd-sheettab:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-sheettab.is-active`
pub const VD_SHEETTAB_IS_ACTIVE: Rule = Rule {
    selector: ".vd-sheettab.is-active",
    decls: &[Decl::Background(Paint::Token(ColorToken::AccentTint)), Decl::Color(Paint::Token(ColorToken::Accent))],
};

/// `.vd-sheettab.is-hidden`
pub const VD_SHEETTAB_IS_HIDDEN: Rule =
    Rule { selector: ".vd-sheettab.is-hidden", decls: &[Decl::Keyword("font-style", "italic"), Decl::Opacity(0.8)] };

/// `.vd-stats`
pub const VD_STATS: Rule = Rule {
    selector: ".vd-stats",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Gap(16.0),
        Decl::Font(Font { italic: false, weight: 400, size: 12.0, line: 16.0, mono: true }),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Keyword("white-space", "nowrap"),
    ],
};

/// `.vd-stats b`
pub const VD_STATS_B: Rule =
    Rule { selector: ".vd-stats b", decls: &[Decl::Color(Paint::Token(ColorToken::Text)), Decl::FontWeight(500)] };

/// `.vd-notes`
pub const VD_NOTES: Rule = Rule {
    selector: ".vd-notes",
    decls: &[
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::BorderTop(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) }),
        Decl::Color(Paint::Token(ColorToken::Text)),
    ],
};

/// `.vd-notes__head`
pub const VD_NOTES_HEAD: Rule = Rule {
    selector: ".vd-notes__head",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(4.0),
        Decl::Height(Len::Px(32.0)),
        Decl::Padding([0.0, 12.0, 0.0, 12.0]),
        Decl::Border(None),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: false, weight: 500, size: 12.0, line: 16.0, mono: false }),
        Decl::Width(Len::Percent(100.0)),
        Decl::Keyword("cursor", "pointer"),
    ],
};

/// `.vd-notes__head .vd-icon`
pub const VD_NOTES_HEAD_ICON: Rule =
    Rule { selector: ".vd-notes__head .vd-icon", decls: &[Decl::Width(Len::Px(16.0)), Decl::Height(Len::Px(16.0))] };

/// `.vd-notes__body`
pub const VD_NOTES_BODY: Rule = Rule {
    selector: ".vd-notes__body",
    decls: &[
        Decl::Padding([4.0, 16.0, 12.0, 16.0]),
        Decl::Font(Font { italic: false, weight: 400, size: 14.0, line: 20.0, mono: false }),
        Decl::MaxHeight(Len::Px(120.0)),
        Decl::Keyword("overflow", "auto"),
    ],
};

/// `.vd-show`
pub const VD_SHOW: Rule = Rule {
    selector: ".vd-show",
    decls: &[
        Decl::Keyword("position", "relative"),
        Decl::Background(Paint::Token(ColorToken::Stage)),
        Decl::Width(Len::Percent(100.0)),
        Decl::Height(Len::Percent(100.0)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::Keyword("overflow", "hidden"),
    ],
};

/// `.vd-show .vd-slide`
pub const VD_SHOW_SLIDE: Rule =
    Rule { selector: ".vd-show .vd-slide", decls: &[Decl::Width(Len::Min { px: 960.0, percent: 80.0 })] };

/// `.vd-showbar`
pub const VD_SHOWBAR: Rule = Rule {
    selector: ".vd-showbar",
    decls: &[
        Decl::Keyword("position", "absolute"),
        Decl::Bottom(Len::Px(16.0)),
        Decl::Left(Len::Percent(50.0)),
        Decl::Transform(Transform::TranslateX(Len::Percent(-50.0))),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(4.0),
        Decl::Padding([4.0, 8.0, 4.0, 8.0]),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Token(ColorToken::StageBar)),
        Decl::Color(Paint::Token(ColorToken::OnStage)),
        Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false }),
    ],
};

/// `.vd-showbar .vd-iconbtn`
pub const VD_SHOWBAR_ICONBTN: Rule =
    Rule { selector: ".vd-showbar .vd-iconbtn", decls: &[Decl::Color(Paint::Token(ColorToken::OnStage))] };

/// `.vd-showbar .vd-iconbtn:hover`
pub const VD_SHOWBAR_ICONBTN_HOVER: Rule =
    Rule { selector: ".vd-showbar .vd-iconbtn:hover", decls: &[Decl::Background(Paint::Literal(Rgba(0xFFFF_FF26)))] };

/// `.vd-progress`
pub const VD_PROGRESS: Rule = Rule {
    selector: ".vd-progress",
    decls: &[
        Decl::Height(Len::Px(PROGRESS_H)),
        Decl::Background(Paint::Transparent),
        Decl::Keyword("overflow", "hidden"),
    ],
};

/// `.vd-progress i`
pub const VD_PROGRESS_I: Rule = Rule {
    selector: ".vd-progress i",
    decls: &[
        Decl::Keyword("display", "block"),
        Decl::Height(Len::Percent(100.0)),
        Decl::Background(Paint::BrandGradient),
        Decl::Width(Len::Percent(40.0)),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
    ],
};

/// `.vd-state`
pub const VD_STATE: Rule = Rule {
    selector: ".vd-state",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("flex-direction", "column"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::Keyword("text-align", "center"),
        Decl::Gap(SPACE_3),
        Decl::Padding([SPACE_6, SPACE_6, SPACE_6, SPACE_6]),
        Decl::Height(Len::Percent(100.0)),
        Decl::Color(Paint::Token(ColorToken::Text)),
    ],
};

/// `.vd-state__title`
pub const VD_STATE_TITLE: Rule = Rule {
    selector: ".vd-state__title",
    decls: &[
        Decl::Font(Font { italic: false, weight: 400, size: 24.0, line: 32.0, mono: false }),
        Decl::LetterSpacingEm(-0.01),
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
    ],
};

/// `.vd-state__text`
pub const VD_STATE_TEXT: Rule = Rule {
    selector: ".vd-state__text",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::MaxWidth(Len::Px(360.0)),
    ],
};

/// `.vd-state__actions`
pub const VD_STATE_ACTIONS: Rule = Rule {
    selector: ".vd-state__actions",
    decls: &[Decl::Keyword("display", "flex"), Decl::Gap(8.0), Decl::MarginTop(Len::Px(8.0))],
};

/// `.vd-state__icon`
pub const VD_STATE_ICON: Rule = Rule {
    selector: ".vd-state__icon",
    decls: &[
        Decl::Width(Len::Px(64.0)),
        Decl::Height(Len::Px(64.0)),
        Decl::Radius([RADIUS_LG, RADIUS_LG, RADIUS_LG, RADIUS_LG]),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Shadow(SHADOW_CARD),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
    ],
};

/// `.vd-state__icon .vd-icon`
pub const VD_STATE_ICON_ICON: Rule =
    Rule { selector: ".vd-state__icon .vd-icon", decls: &[Decl::Width(Len::Px(28.0)), Decl::Height(Len::Px(28.0))] };

/// `.vd-state__icon.is-error`
pub const VD_STATE_ICON_IS_ERROR: Rule =
    Rule { selector: ".vd-state__icon.is-error", decls: &[Decl::Color(Paint::Token(ColorToken::Danger))] };

/// `.vd-drop`
pub const VD_DROP: Rule = Rule {
    selector: ".vd-drop",
    decls: &[
        Decl::Width(Len::Min { px: 520.0, percent: 90.0 }),
        Decl::Padding([48.0, 24.0, 48.0, 24.0]),
        Decl::Border(Some(Line {
            width: 1.5,
            style: LineStyle::Dashed,
            paint: Paint::Token(ColorToken::BorderStrong),
        })),
        Decl::Radius([RADIUS_XL, RADIUS_XL, RADIUS_XL, RADIUS_XL]),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("flex-direction", "column"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(12.0),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
    ],
};

/// `.vd-drop.is-over`
pub const VD_DROP_IS_OVER: Rule = Rule {
    selector: ".vd-drop.is-over",
    decls: &[
        Decl::BorderColor(Paint::Token(ColorToken::Accent)),
        Decl::Background(Paint::Token(ColorToken::AccentTint)),
    ],
};

/// `.vd-formats`
pub const VD_FORMATS: Rule = Rule {
    selector: ".vd-formats",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Gap(16.0),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: false, weight: 400, size: 12.0, line: 16.0, mono: false }),
    ],
};

/// `.vd-formats span`
pub const VD_FORMATS_SPAN: Rule = Rule {
    selector: ".vd-formats span",
    decls: &[Decl::Keyword("display", "flex"), Decl::Keyword("align-items", "center"), Decl::Gap(4.0)],
};

/// `.vd-recent`
pub const VD_RECENT: Rule = Rule {
    selector: ".vd-recent",
    decls: &[Decl::Width(Len::Min { px: 520.0, percent: 90.0 }), Decl::MarginTop(Len::Px(16.0))],
};

/// `.vd-recent h5`
pub const VD_RECENT_H5: Rule = Rule {
    selector: ".vd-recent h5",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(4.0), Len::Px(0.0)]),
        Decl::Font(Font { italic: false, weight: 500, size: 12.0, line: 16.0, mono: false }),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
    ],
};

/// `.vd-recent button`
pub const VD_RECENT_BUTTON: Rule = Rule {
    selector: ".vd-recent button",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(8.0),
        Decl::Width(Len::Percent(100.0)),
        Decl::Height(Len::Px(40.0)),
        Decl::Padding([0.0, 10.0, 0.0, 10.0]),
        Decl::Border(None),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 400, size: 14.0, line: 20.0, mono: false }),
        Decl::Keyword("cursor", "pointer"),
        Decl::Keyword("text-align", "left"),
    ],
};

/// `.vd-recent button:hover`
pub const VD_RECENT_BUTTON_HOVER: Rule =
    Rule { selector: ".vd-recent button:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-recent .vd-icon`
pub const VD_RECENT_ICON: Rule = Rule {
    selector: ".vd-recent .vd-icon",
    decls: &[Decl::Width(Len::Px(18.0)), Decl::Height(Len::Px(18.0)), Decl::Color(Paint::Token(ColorToken::TextMuted))],
};

/// `.vd-recent small`
pub const VD_RECENT_SMALL: Rule = Rule {
    selector: ".vd-recent small",
    decls: &[Decl::MarginLeft(Len::Auto), Decl::Color(Paint::Token(ColorToken::TextMuted)), Decl::FontSize(12.0)],
};

/// `.vd-scrim`
pub const VD_SCRIM: Rule = Rule {
    selector: ".vd-scrim",
    decls: &[
        Decl::Keyword("position", "absolute"),
        Decl::Inset(Len::Px(0.0)),
        Decl::Background(Paint::Token(ColorToken::Scrim)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::ZIndex(Z_MODAL),
    ],
};

/// `.vd-modal`
pub const VD_MODAL: Rule = Rule {
    selector: ".vd-modal",
    decls: &[
        Decl::Width(Len::Px(380.0)),
        Decl::Padding([28.0, 28.0, 28.0, 28.0]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_XL, RADIUS_XL, RADIUS_XL, RADIUS_XL]),
        Decl::Shadow(SHADOW_MODAL),
        Decl::Color(Paint::Token(ColorToken::Text)),
    ],
};

/// `.vd-modal h3`
pub const VD_MODAL_H3: Rule = Rule {
    selector: ".vd-modal h3",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(4.0), Len::Px(0.0)]),
        Decl::Font(Font { italic: false, weight: 500, size: 16.0, line: 24.0, mono: false }),
    ],
};

/// `.vd-modal p`
pub const VD_MODAL_P: Rule = Rule {
    selector: ".vd-modal p",
    decls: &[
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(16.0), Len::Px(0.0)]),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
    ],
};

/// `.vd-modal input`
pub const VD_MODAL_INPUT: Rule = Rule {
    selector: ".vd-modal input",
    decls: &[
        Decl::Width(Len::Percent(100.0)),
        Decl::Height(Len::Px(40.0)),
        Decl::Padding([0.0, 14.0, 0.0, 14.0]),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::BorderStrong) })),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Font(Font { italic: false, weight: 400, size: 14.0, line: 20.0, mono: false }),
    ],
};

/// `.vd-modal__err`
pub const VD_MODAL_ERR: Rule = Rule {
    selector: ".vd-modal__err",
    decls: &[
        Decl::Color(Paint::Token(ColorToken::Danger)),
        Decl::Font(Font { italic: false, weight: 500, size: 12.0, line: 16.0, mono: false }),
        Decl::MarginTop(Len::Px(6.0)),
        Decl::Keyword("display", "flex"),
        Decl::Gap(4.0),
        Decl::Keyword("align-items", "center"),
    ],
};

/// `.vd-modal__err .vd-icon`
pub const VD_MODAL_ERR_ICON: Rule =
    Rule { selector: ".vd-modal__err .vd-icon", decls: &[Decl::Width(Len::Px(14.0)), Decl::Height(Len::Px(14.0))] };

/// `.vd-modal__head`
pub const VD_MODAL_HEAD: Rule = Rule {
    selector: ".vd-modal__head",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(12.0),
        Decl::MarginBottom(Len::Px(8.0)),
    ],
};

/// `.vd-modal__head h3`
pub const VD_MODAL_HEAD_H3: Rule = Rule {
    selector: ".vd-modal__head h3",
    decls: &[Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)])],
};

/// `.vd-modal__badge`
pub const VD_MODAL_BADGE: Rule = Rule {
    selector: ".vd-modal__badge",
    decls: &[
        Decl::Flex(Flex::None),
        Decl::Width(Len::Px(40.0)),
        Decl::Height(Len::Px(40.0)),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::Background(Paint::Token(ColorToken::AccentTint)),
        Decl::Color(Paint::Token(ColorToken::Accent)),
    ],
};

/// `.vd-modal__badge.is-warning`
pub const VD_MODAL_BADGE_IS_WARNING: Rule = Rule {
    selector: ".vd-modal__badge.is-warning",
    decls: &[Decl::Background(Paint::Mix(ColorToken::HitCurrent, 24.0)), Decl::Color(Paint::Token(ColorToken::Text))],
};

/// `.vd-modal__badge.is-danger`
pub const VD_MODAL_BADGE_IS_DANGER: Rule = Rule {
    selector: ".vd-modal__badge.is-danger",
    decls: &[Decl::Background(Paint::Mix(ColorToken::Danger, 16.0)), Decl::Color(Paint::Token(ColorToken::Danger))],
};

/// `.vd-modal__badge .vd-icon`
pub const VD_MODAL_BADGE_ICON: Rule =
    Rule { selector: ".vd-modal__badge .vd-icon", decls: &[Decl::Width(Len::Px(20.0)), Decl::Height(Len::Px(20.0))] };

/// `.vd-modal__detail`
pub const VD_MODAL_DETAIL: Rule = Rule {
    selector: ".vd-modal__detail",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(8.0),
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(12.0), Len::Px(0.0)]),
        Decl::Padding([10.0, 14.0, 10.0, 14.0]),
        Decl::Background(Paint::Token(ColorToken::Sidebar)),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Color(Paint::Token(ColorToken::Text)),
    ],
};

/// `.vd-modal__detail .vd-icon`
pub const VD_MODAL_DETAIL_ICON: Rule = Rule {
    selector: ".vd-modal__detail .vd-icon",
    decls: &[Decl::Width(Len::Px(18.0)), Decl::Height(Len::Px(18.0)), Decl::Color(Paint::Token(ColorToken::TextMuted))],
};

/// `.vd-modal__detail .vd-modal__url`
pub const VD_MODAL_DETAIL_MODAL_URL: Rule = Rule {
    selector: ".vd-modal__detail .vd-modal__url",
    decls: &[
        Decl::Font(Font { italic: false, weight: 400, size: 13.0, line: 20.0, mono: true }),
        Decl::Keyword("word-break", "break-all"),
    ],
};

/// `.vd-modal__actions`
pub const VD_MODAL_ACTIONS: Rule = Rule {
    selector: ".vd-modal__actions",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("justify-content", "flex-end"),
        Decl::Gap(8.0),
        Decl::MarginTop(Len::Px(20.0)),
    ],
};

/// `.vd-toast`
pub const VD_TOAST: Rule = Rule {
    selector: ".vd-toast",
    decls: &[
        Decl::Tone(Paint::Token(ColorToken::Accent)),
        Decl::ToneInk(Paint::Token(ColorToken::OnAccent)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "flex-start"),
        Decl::Gap(12.0),
        Decl::Padding([14.0, 14.0, 14.0, 14.0]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Color(Paint::Token(ColorToken::Text)),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_MD, RADIUS_MD, RADIUS_MD, RADIUS_MD]),
        Decl::Shadow(SHADOW_POPOVER),
        Decl::Font(Font { italic: false, weight: 400, size: 13.0, line: 20.0, mono: false }),
    ],
};

/// `.vd-toast.is-success`
pub const VD_TOAST_IS_SUCCESS: Rule =
    Rule { selector: ".vd-toast.is-success", decls: &[Decl::Tone(Paint::Token(ColorToken::Success))] };

/// `.vd-toast.is-warning`
pub const VD_TOAST_IS_WARNING: Rule = Rule {
    selector: ".vd-toast.is-warning",
    decls: &[Decl::Tone(Paint::Token(ColorToken::HitCurrent)), Decl::ToneInk(Paint::Token(ColorToken::HitInk))],
};

/// `.vd-toast.is-error`
pub const VD_TOAST_IS_ERROR: Rule =
    Rule { selector: ".vd-toast.is-error", decls: &[Decl::Tone(Paint::Token(ColorToken::Danger))] };

/// `.vd-toast__icon`
pub const VD_TOAST_ICON: Rule = Rule {
    selector: ".vd-toast__icon",
    decls: &[
        Decl::Flex(Flex::None),
        Decl::Width(Len::Px(28.0)),
        Decl::Height(Len::Px(28.0)),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::Background(Paint::Tone),
        Decl::Color(Paint::ToneInk),
    ],
};

/// `.vd-toast__icon .vd-icon`
pub const VD_TOAST_ICON_ICON: Rule =
    Rule { selector: ".vd-toast__icon .vd-icon", decls: &[Decl::Width(Len::Px(16.0)), Decl::Height(Len::Px(16.0))] };

/// `.vd-toast__body`
pub const VD_TOAST_BODY: Rule = Rule {
    selector: ".vd-toast__body",
    decls: &[
        Decl::Flex(Flex::Grow(1.0)),
        Decl::MinWidth(Len::Px(0.0)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("flex-direction", "column"),
        Decl::Keyword("word-break", "break-word"),
    ],
};

/// `.vd-toast__title`
pub const VD_TOAST_TITLE: Rule = Rule {
    selector: ".vd-toast__title",
    decls: &[Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false })],
};

/// `.vd-toast__message`
pub const VD_TOAST_MESSAGE: Rule =
    Rule { selector: ".vd-toast__message", decls: &[Decl::Color(Paint::Token(ColorToken::Text))] };

/// `.vd-toast__title+.vd-toast__message`
pub const VD_TOAST_TITLE_THEN_TOAST_MESSAGE: Rule = Rule {
    selector: ".vd-toast__title+.vd-toast__message",
    decls: &[Decl::Color(Paint::Token(ColorToken::TextMuted))],
};

/// `.vd-toast__count`
pub const VD_TOAST_COUNT: Rule = Rule {
    selector: ".vd-toast__count",
    decls: &[
        Decl::Flex(Flex::None),
        Decl::Keyword("align-self", "center"),
        Decl::Padding([0.0, 8.0, 0.0, 8.0]),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Token(ColorToken::Hover)),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: false, weight: 500, size: 12.0, line: 20.0, mono: false }),
    ],
};

/// `.vd-toast__action`
pub const VD_TOAST_ACTION: Rule = Rule {
    selector: ".vd-toast__action",
    decls: &[
        Decl::Flex(Flex::None),
        Decl::Keyword("align-self", "center"),
        Decl::Height(Len::Px(30.0)),
        Decl::Padding([0.0, 14.0, 0.0, 14.0]),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::Accent)),
        Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false }),
        Decl::Keyword("cursor", "pointer"),
    ],
};

/// `.vd-toast__action:hover`
pub const VD_TOAST_ACTION_HOVER: Rule =
    Rule { selector: ".vd-toast__action:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-toast__close`
pub const VD_TOAST_CLOSE: Rule = Rule {
    selector: ".vd-toast__close",
    decls: &[
        Decl::Flex(Flex::None),
        Decl::Width(Len::Px(24.0)),
        Decl::Height(Len::Px(24.0)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::Padding([0.0, 0.0, 0.0, 0.0]),
        Decl::Border(None),
        Decl::Radius([RADIUS_SM, RADIUS_SM, RADIUS_SM, RADIUS_SM]),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Keyword("cursor", "pointer"),
    ],
};

/// `.vd-toast__close:hover`
pub const VD_TOAST_CLOSE_HOVER: Rule = Rule {
    selector: ".vd-toast__close:hover",
    decls: &[Decl::Background(Paint::Token(ColorToken::Hover)), Decl::Color(Paint::Token(ColorToken::Text))],
};

/// `.vd-tabstrip`
pub const VD_TABSTRIP: Rule = Rule {
    selector: ".vd-tabstrip",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(6.0),
        Decl::Height(Len::Px(48.0)),
        Decl::Padding([8.0, 8.0, 0.0, 8.0]),
        Decl::Background(Paint::Transparent),
        Decl::Flex(Flex::None),
    ],
};

/// `.vd-tabstrip__list`
pub const VD_TABSTRIP_LIST: Rule = Rule {
    selector: ".vd-tabstrip__list",
    decls: &[
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(6.0),
        Decl::MinWidth(Len::Px(0.0)),
        Decl::Height(Len::Percent(100.0)),
        Decl::Keyword("overflow-x", "auto"),
        Decl::Keyword("scrollbar-width", "none"),
    ],
};

/// `.vd-tabstrip__list::-webkit-scrollbar`
pub const VD_TABSTRIP_LIST_SCROLLBAR: Rule =
    Rule { selector: ".vd-tabstrip__list::-webkit-scrollbar", decls: &[Decl::Keyword("display", "none")] };

/// `.vd-tabstrip .vd-iconbtn`
pub const VD_TABSTRIP_ICONBTN: Rule = Rule {
    selector: ".vd-tabstrip .vd-iconbtn",
    decls: &[
        Decl::Width(Len::Px(CONTROL)),
        Decl::Height(Len::Px(CONTROL)),
        Decl::Flex(Flex::None),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Shadow(SHADOW_CARD),
    ],
};

/// `.vd-tabstrip .vd-iconbtn:hover`
pub const VD_TABSTRIP_ICONBTN_HOVER: Rule =
    Rule { selector: ".vd-tabstrip .vd-iconbtn:hover", decls: &[Decl::Background(Paint::Token(ColorToken::Hover))] };

/// `.vd-tabstrip .vd-icon`
pub const VD_TABSTRIP_ICON: Rule =
    Rule { selector: ".vd-tabstrip .vd-icon", decls: &[Decl::Width(Len::Px(16.0)), Decl::Height(Len::Px(16.0))] };

/// `.vd-tabstrip .vd-tip`
pub const VD_TABSTRIP_TIP: Rule = Rule {
    selector: ".vd-tabstrip .vd-tip",
    decls: &[Decl::Left(Len::Auto), Decl::Right(Len::Px(0.0)), Decl::Transform(Transform::None)],
};

/// `.vd-doctab`
pub const VD_DOCTAB: Rule = Rule {
    selector: ".vd-doctab",
    decls: &[
        Decl::Keyword("position", "relative"),
        Decl::Flex(Flex::Basis { grow: 0.0, shrink: 1.0, px: 220.0 }),
        Decl::MinWidth(Len::Px(112.0)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Height(Len::Percent(100.0)),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) })),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Shadow(SHADOW_CARD),
        Decl::Color(Paint::Token(ColorToken::TextMuted)),
        Decl::Font(Font { italic: false, weight: 500, size: 13.0, line: 20.0, mono: false }),
    ],
};

/// `.vd-doctab:hover`
pub const VD_DOCTAB_HOVER: Rule = Rule {
    selector: ".vd-doctab:hover",
    decls: &[Decl::Background(Paint::Token(ColorToken::Sidebar)), Decl::Color(Paint::Token(ColorToken::Text))],
};

/// `.vd-doctab.is-active`
pub const VD_DOCTAB_IS_ACTIVE: Rule = Rule {
    selector: ".vd-doctab.is-active",
    decls: &[
        Decl::Background(Paint::BrandGradient),
        Decl::BorderColor(Paint::Transparent),
        Decl::Color(Paint::Token(ColorToken::OnBrand)),
    ],
};

/// `.vd-doctab__main`
pub const VD_DOCTAB_MAIN: Rule = Rule {
    selector: ".vd-doctab__main",
    decls: &[
        Decl::Flex(Flex::Grow(1.0)),
        Decl::MinWidth(Len::Px(0.0)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Gap(8.0),
        Decl::Height(Len::Percent(100.0)),
        Decl::Padding([0.0, 4.0, 0.0, 16.0]),
        Decl::Border(None),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Inherit),
        Decl::FontInherit,
        Decl::Keyword("text-align", "left"),
        Decl::Keyword("cursor", "pointer"),
    ],
};

/// `.vd-doctab__name`
pub const VD_DOCTAB_NAME: Rule = Rule {
    selector: ".vd-doctab__name",
    decls: &[
        Decl::Flex(Flex::Grow(1.0)),
        Decl::MinWidth(Len::Px(0.0)),
        Decl::Keyword("overflow", "hidden"),
        Decl::Keyword("text-overflow", "ellipsis"),
        Decl::Keyword("white-space", "nowrap"),
    ],
};

/// `.vd-doctab__dot`
pub const VD_DOCTAB_DOT: Rule = Rule {
    selector: ".vd-doctab__dot",
    decls: &[
        Decl::Flex(Flex::None),
        Decl::Width(Len::Px(8.0)),
        Decl::Height(Len::Px(8.0)),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Token(ColorToken::HitCurrent)),
    ],
};

/// `.vd-doctab__close`
pub const VD_DOCTAB_CLOSE: Rule = Rule {
    selector: ".vd-doctab__close",
    decls: &[
        Decl::Flex(Flex::None),
        Decl::Width(Len::Px(24.0)),
        Decl::Height(Len::Px(24.0)),
        Decl::MarginRight(Len::Px(8.0)),
        Decl::Keyword("display", "flex"),
        Decl::Keyword("align-items", "center"),
        Decl::Keyword("justify-content", "center"),
        Decl::Padding([0.0, 0.0, 0.0, 0.0]),
        Decl::Border(None),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Transparent),
        Decl::Color(Paint::Inherit),
        Decl::Keyword("cursor", "pointer"),
        Decl::Opacity(0.0),
    ],
};

/// `.vd-doctab:hover .vd-doctab__close`
pub const VD_DOCTAB_HOVER_DOCTAB_CLOSE: Rule =
    Rule { selector: ".vd-doctab:hover .vd-doctab__close", decls: &[Decl::Opacity(1.0)] };

/// `.vd-doctab.is-active .vd-doctab__close`
pub const VD_DOCTAB_IS_ACTIVE_DOCTAB_CLOSE: Rule =
    Rule { selector: ".vd-doctab.is-active .vd-doctab__close", decls: &[Decl::Opacity(1.0)] };

/// `.vd-doctab__close:focus-visible`
pub const VD_DOCTAB_CLOSE_FOCUS_VISIBLE: Rule =
    Rule { selector: ".vd-doctab__close:focus-visible", decls: &[Decl::Opacity(1.0)] };

/// `.vd-doctab__close:hover`
pub const VD_DOCTAB_CLOSE_HOVER: Rule = Rule {
    selector: ".vd-doctab__close:hover",
    decls: &[Decl::Background(Paint::Token(ColorToken::Pressed)), Decl::Color(Paint::Inherit)],
};

/// `.vd-doctab.is-pending`
pub const VD_DOCTAB_IS_PENDING: Rule =
    Rule { selector: ".vd-doctab.is-pending", decls: &[Decl::Keyword("cursor", "progress"), Decl::Opacity(0.75)] };

/// `.vd-spinner`
pub const VD_SPINNER: Rule = Rule {
    selector: ".vd-spinner",
    decls: &[
        Decl::Flex(Flex::None),
        Decl::Width(Len::Px(14.0)),
        Decl::Height(Len::Px(14.0)),
        Decl::Border(Some(Line { width: 2.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::BorderStrong) })),
        Decl::BorderTopColor(Paint::Token(ColorToken::Accent)),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Animation { name: "vd-spin", ms: 800, repeats: true },
    ],
};

/// `.vd-pageind`
pub const VD_PAGEIND: Rule = Rule {
    selector: ".vd-pageind",
    decls: &[
        Decl::Keyword("display", "inline-flex"),
        Decl::Padding([4.0, 12.0, 4.0, 12.0]),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Token(ColorToken::Tooltip)),
        Decl::Color(Paint::Token(ColorToken::OnTooltip)),
        Decl::Font(Font { italic: false, weight: 500, size: 12.0, line: 16.0, mono: false }),
        Decl::Shadow(SHADOW_POPOVER),
    ],
};

/// `.vd-slidegrid`
pub const VD_SLIDEGRID: Rule = Rule {
    selector: ".vd-slidegrid",
    decls: &[
        Decl::Keyword("display", "grid"),
        Decl::GridColumnMin(180.0),
        Decl::Gap(16.0),
        Decl::Padding([24.0, 24.0, 24.0, 24.0]),
    ],
};

/// `.vd-slidegrid .vd-thumb`
pub const VD_SLIDEGRID_THUMB: Rule =
    Rule { selector: ".vd-slidegrid .vd-thumb", decls: &[Decl::Padding([6.0, 6.0, 6.0, 6.0])] };

/// `.vd-drawer`
pub const VD_DRAWER: Rule = Rule {
    selector: ".vd-drawer",
    decls: &[
        Decl::Keyword("position", "absolute"),
        Decl::Top(Len::Px(0.0)),
        Decl::Bottom(Len::Px(0.0)),
        Decl::Left(Len::Px(0.0)),
        Decl::Keyword("display", "flex"),
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
        Decl::Radius([0.0, RADIUS_LG, RADIUS_LG, 0.0]),
        Decl::ZIndex(Z_DRAWER),
        Decl::Shadow(SHADOW_MODAL),
    ],
};

/// `.vd-drawer .vd-sidebar`
pub const VD_DRAWER_SIDEBAR: Rule = Rule {
    selector: ".vd-drawer .vd-sidebar",
    decls: &[
        Decl::Flex(Flex::Grow(1.0)),
        Decl::Margin([Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)]),
        Decl::Border(None),
        Decl::RadiusInherit,
        Decl::Background(Paint::Token(ColorToken::Topbar)),
    ],
};

/// `.vd-drawerscrim`
pub const VD_DRAWERSCRIM: Rule = Rule {
    selector: ".vd-drawerscrim",
    decls: &[
        Decl::Keyword("position", "absolute"),
        Decl::Inset(Len::Px(0.0)),
        Decl::Background(Paint::Token(ColorToken::Scrim)),
        Decl::ZIndex(29),
    ],
};

/// Every entry, in the order of the design stylesheet.
pub const RULES: &[&Rule] = &[
    &VD_ICON,
    &VD_TIPWRAP,
    &VD_TIP,
    &VD_TIP_KBD,
    &VD_TIPWRAP_HOVER_TIP,
    &VD_TIPWRAP_FOCUS_WITHIN_TIP,
    &VD_TIP_IS_SHOWN,
    &VD_ICONBTN,
    &VD_ICONBTN_HOVER,
    &VD_ICONBTN_ACTIVE,
    &VD_ICONBTN_IS_ACTIVE,
    &VD_ICONBTN_DISABLED,
    &VD_BTN,
    &VD_BTN_HOVER,
    &VD_BTN_IS_PRIMARY,
    &VD_BTN_IS_PRIMARY_HOVER,
    &VD_BADGE,
    &VD_FILE,
    &VD_FILE_HOVER,
    &VD_FILE_NAME,
    &VD_TOPBAR,
    &VD_TOPBAR_SPACER,
    &VD_SEP,
    &VD_PAGER,
    &VD_PAGEINPUT,
    &VD_PAGEINPUT_IS_INVALID,
    &VD_PAGER_TOTAL,
    &VD_ZOOM,
    &VD_SELECT,
    &VD_SELECT_HOVER,
    &VD_SELECT_ICON,
    &VD_MENU,
    &VD_MENU_ITEM,
    &VD_MENU_ITEM_HOVER,
    &VD_MENU_ITEM_ICON,
    &VD_MENU_ITEM_KBD,
    &VD_MENU_HINT,
    &VD_MENU_DIV,
    &VD_SHELL,
    &VD_SHELL_BODY,
    &VD_SIDEBAR,
    &VD_SIDEBAR_TABS,
    &VD_TAB,
    &VD_TAB_ICON,
    &VD_TAB_HOVER,
    &VD_TAB_IS_ACTIVE,
    &VD_SIDEBAR_SCROLL,
    &VD_CANVAS,
    &VD_PAGES,
    &VD_STATUSBAR,
    &VD_STATUSBAR_SPACER,
    &VD_THUMBS,
    &VD_THUMB,
    &VD_THUMB_HOVER,
    &VD_THUMB_IMG,
    &VD_THUMB_IMG_I,
    &VD_THUMB_IMG_I_H,
    &VD_THUMB_IS_ACTIVE,
    &VD_THUMB_IS_ACTIVE_THUMB_IMG,
    &VD_THUMB_PAGE_THUMB_IMG,
    &VD_THUMB_SLIDE_THUMB_IMG,
    &VD_OUTLINE,
    &VD_OUTLINE_ROW,
    &VD_OUTLINE_ROW_HOVER,
    &VD_OUTLINE_ROW_IS_ACTIVE,
    &VD_OUTLINE_ROW_ICON,
    &VD_OUTLINE_LVL2,
    &VD_OUTLINE_LVL3,
    &VD_SHEETROW,
    &VD_SHEETROW_IS_ACTIVE,
    &VD_SHEETROW_IS_HIDDEN,
    &VD_SHEETROW_ICON,
    &VD_PAPER,
    &VD_PAPER_H4,
    &VD_PAPER_P,
    &VD_PAPER_MARK_HIT,
    &VD_PAPER_MARK_CUR,
    &VD_SKEL_I,
    &VD_SKEL_I_H,
    &VD_SKEL_I_S,
    &VD_SLIDE,
    &VD_SLIDE_H4,
    &VD_SLIDE_P,
    &VD_SEARCH,
    &VD_SEARCH_ICON,
    &VD_SEARCH_FIELD,
    &VD_SEARCH_FIELD_FOCUS,
    &VD_SEARCH_COUNT,
    &VD_SEARCH_COUNT_IS_NONE,
    &VD_CHECK,
    &VD_CHECK_INPUT,
    &VD_POPOVER,
    &VD_POPOVER_TITLE,
    &VD_POPOVER_ROW,
    &VD_POPOVER_ROW_INPUT,
    &VD_CELLBAR,
    &VD_CELLBAR_ADDR,
    &VD_CELLBAR_FX,
    &VD_CELLBAR_FORMULA,
    &VD_CELLBAR_FORMULA_SCROLLBAR,
    &VD_CELLBAR_TOGGLE,
    &VD_CELLBAR_TOGGLE_HOVER,
    &VD_CELLBAR_IS_OPEN,
    &VD_CELLBAR_IS_OPEN_CELLBAR_FX,
    &VD_CELLBAR_IS_OPEN_CELLBAR_RO,
    &VD_CELLBAR_IS_OPEN_CELLBAR_FORMULA,
    &VD_CELLBAR_IS_OPEN_CELLBAR_FORMULA_SCROLLBAR,
    &VD_CELLBAR_RO,
    &VD_GRID,
    &VD_GRID_TH,
    &VD_GRID_TH_RH,
    &VD_GRID_TH_IS_SEL,
    &VD_GRID_TD_ROWH_IS_SEL,
    &VD_GRID_TD,
    &VD_GRID_TD_ROWH,
    &VD_GRID_TD_NUM,
    &VD_GRID_TD_FROZEN,
    &VD_GRID_TD_IN_RANGE,
    &VD_GRID_TD_IS_CELL,
    &VD_GRID_NO_LINES_TD,
    &VD_SHEETTABS,
    &VD_SHEETTABS_LIST,
    &VD_SHEETTAB,
    &VD_SHEETTAB_HOVER,
    &VD_SHEETTAB_IS_ACTIVE,
    &VD_SHEETTAB_IS_HIDDEN,
    &VD_STATS,
    &VD_STATS_B,
    &VD_NOTES,
    &VD_NOTES_HEAD,
    &VD_NOTES_HEAD_ICON,
    &VD_NOTES_BODY,
    &VD_SHOW,
    &VD_SHOW_SLIDE,
    &VD_SHOWBAR,
    &VD_SHOWBAR_ICONBTN,
    &VD_SHOWBAR_ICONBTN_HOVER,
    &VD_PROGRESS,
    &VD_PROGRESS_I,
    &VD_STATE,
    &VD_STATE_TITLE,
    &VD_STATE_TEXT,
    &VD_STATE_ACTIONS,
    &VD_STATE_ICON,
    &VD_STATE_ICON_ICON,
    &VD_STATE_ICON_IS_ERROR,
    &VD_DROP,
    &VD_DROP_IS_OVER,
    &VD_FORMATS,
    &VD_FORMATS_SPAN,
    &VD_RECENT,
    &VD_RECENT_H5,
    &VD_RECENT_BUTTON,
    &VD_RECENT_BUTTON_HOVER,
    &VD_RECENT_ICON,
    &VD_RECENT_SMALL,
    &VD_SCRIM,
    &VD_MODAL,
    &VD_MODAL_H3,
    &VD_MODAL_P,
    &VD_MODAL_INPUT,
    &VD_MODAL_ERR,
    &VD_MODAL_ERR_ICON,
    &VD_MODAL_HEAD,
    &VD_MODAL_HEAD_H3,
    &VD_MODAL_BADGE,
    &VD_MODAL_BADGE_IS_WARNING,
    &VD_MODAL_BADGE_IS_DANGER,
    &VD_MODAL_BADGE_ICON,
    &VD_MODAL_DETAIL,
    &VD_MODAL_DETAIL_ICON,
    &VD_MODAL_DETAIL_MODAL_URL,
    &VD_MODAL_ACTIONS,
    &VD_TOAST,
    &VD_TOAST_IS_SUCCESS,
    &VD_TOAST_IS_WARNING,
    &VD_TOAST_IS_ERROR,
    &VD_TOAST_ICON,
    &VD_TOAST_ICON_ICON,
    &VD_TOAST_BODY,
    &VD_TOAST_TITLE,
    &VD_TOAST_MESSAGE,
    &VD_TOAST_TITLE_THEN_TOAST_MESSAGE,
    &VD_TOAST_COUNT,
    &VD_TOAST_ACTION,
    &VD_TOAST_ACTION_HOVER,
    &VD_TOAST_CLOSE,
    &VD_TOAST_CLOSE_HOVER,
    &VD_TABSTRIP,
    &VD_TABSTRIP_LIST,
    &VD_TABSTRIP_LIST_SCROLLBAR,
    &VD_TABSTRIP_ICONBTN,
    &VD_TABSTRIP_ICONBTN_HOVER,
    &VD_TABSTRIP_ICON,
    &VD_TABSTRIP_TIP,
    &VD_DOCTAB,
    &VD_DOCTAB_HOVER,
    &VD_DOCTAB_IS_ACTIVE,
    &VD_DOCTAB_MAIN,
    &VD_DOCTAB_NAME,
    &VD_DOCTAB_DOT,
    &VD_DOCTAB_CLOSE,
    &VD_DOCTAB_HOVER_DOCTAB_CLOSE,
    &VD_DOCTAB_IS_ACTIVE_DOCTAB_CLOSE,
    &VD_DOCTAB_CLOSE_FOCUS_VISIBLE,
    &VD_DOCTAB_CLOSE_HOVER,
    &VD_DOCTAB_IS_PENDING,
    &VD_SPINNER,
    &VD_PAGEIND,
    &VD_SLIDEGRID,
    &VD_SLIDEGRID_THUMB,
    &VD_DRAWER,
    &VD_DRAWER_SIDEBAR,
    &VD_DRAWERSCRIM,
];

// Why a rule has no entry: the desktop does not show it
const PHONE_FRAME: &str =
    "a `.vd-mobile` phone-frame rule; the desktop app never puts that class on (design README, deviations)";
const BOTTOM_SHEET: &str = "the phone bottom sheet; the desktop More menu is a popover";
const PHONE_NAV: &str = "the phone bottom navigation bar of the slide screen";
const PHONE_SEARCH: &str = "the phone search bar; the desktop search bar is `.vd-search`";
const PHONE_SETTING: &str = "a control of the phone settings sheet only";

/// The design rules the desktop does not show, each with its reason.
pub const NOT_SHOWN: &[(&str, &str)] = &[
    (".vd-sheet", BOTTOM_SHEET),
    (".vd-sheet__grab", BOTTOM_SHEET),
    (".vd-sheet__title", BOTTOM_SHEET),
    (".vd-sheet .vd-menu", BOTTOM_SHEET),
    (".vd-sheet .vd-menu__item", BOTTOM_SHEET),
    (".vd-search--mobile", PHONE_SEARCH),
    (".vd-search--mobile .vd-search__field", PHONE_SEARCH),
    (".vd-search--mobile .vd-iconbtn", PHONE_SEARCH),
    (".vd-search--mobile .vd-search__count", PHONE_SEARCH),
    (".vd-mnav", PHONE_NAV),
    (".vd-mnav .vd-iconbtn", PHONE_NAV),
    (".vd-mnav__pos", PHONE_NAV),
    (".vd-mobile .vd-iconbtn", PHONE_FRAME),
    (".vd-mobile .vd-topbar", PHONE_FRAME),
    (".vd-mobile .vd-file", PHONE_FRAME),
    (".vd-mobile .vd-topbar__spacer", PHONE_FRAME),
    (".vd-mobile .vd-pageinput", PHONE_FRAME),
    (".vd-mobile .vd-pager .vd-tipwrap", PHONE_FRAME),
    (".vd-sheet .vd-menu__item kbd", BOTTOM_SHEET),
    (".vd-mobile .vd-sheettabs .vd-iconbtn", PHONE_FRAME),
    (".vd-mobile .vd-sheettabs .vd-stats", PHONE_FRAME),
    (".vd-mobile .vd-sheettab", PHONE_FRAME),
    (".vd-seg", PHONE_SETTING),
    (".vd-seg button", PHONE_SETTING),
    (".vd-seg button.is-active", PHONE_SETTING),
    (".vd-switch", PHONE_SETTING),
    (".vd-switch::after", PHONE_SETTING),
    (".vd-switch.is-on", PHONE_SETTING),
    (".vd-switch.is-on::after", PHONE_SETTING),
    (".vd-sheet--tall", BOTTOM_SHEET),
    (".vd-sheet__head", BOTTOM_SHEET),
    (".vd-sheet__head h3", BOTTOM_SHEET),
    (".vd-sheet__body", BOTTOM_SHEET),
    (".vd-setlabel", PHONE_SETTING),
    (".vd-setgroup", PHONE_SETTING),
    (".vd-setrow", PHONE_SETTING),
    (".vd-setrow+.vd-setrow", PHONE_SETTING),
    (".vd-setrow__main", PHONE_SETTING),
    (".vd-setrow__main .vd-icon", PHONE_SETTING),
    (".vd-setrow__text", PHONE_SETTING),
    (".vd-setrow__label", PHONE_SETTING),
    (".vd-setrow__text small", PHONE_SETTING),
    (".vd-setrow__hint", PHONE_SETTING),
];
