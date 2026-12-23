//! The entries for rules of `$SRC` `packages/ui-dom/src/styles/viewdocs.css` (and two sizes written in its components)
//! that the design sheet does not have. They are not part of [`super::RULES`], which `[F-UI-17]` compares with the
//! design file.

use super::{Decl, Len, Line, LineStyle, Paint, Rule};
use crate::theme::{ColorToken, RADIUS_PILL, RADIUS_XS, STATUSBAR_H, Z_POPOVER};

/// `.vd-btn[disabled]`
pub const VD_BTN_DISABLED: Rule =
    Rule { selector: ".vd-btn[disabled]", decls: &[Decl::Opacity(0.5), Decl::Keyword("cursor", "default")] };

/// `.vd-pop`
pub const VD_POP: Rule = Rule {
    selector: ".vd-pop",
    decls: &[Decl::Top(Len::Offset { percent: 100.0, px: 4.0 }), Decl::Right(Len::Px(0.0)), Decl::ZIndex(Z_POPOVER)],
};

/// `.vd-menu__item.is-checked::after`, the dot of the checked choice
pub const VD_MENU_ITEM_IS_CHECKED_AFTER: Rule = Rule {
    selector: ".vd-menu__item.is-checked::after",
    decls: &[
        Decl::MarginLeft(Len::Auto),
        Decl::Width(Len::Px(8.0)),
        Decl::Height(Len::Px(8.0)),
        Decl::Radius([RADIUS_PILL, RADIUS_PILL, RADIUS_PILL, RADIUS_PILL]),
        Decl::Background(Paint::Token(ColorToken::Accent)),
    ],
};

/// `.vd-menu--select`
pub const VD_MENU_SELECT: Rule = Rule { selector: ".vd-menu--select", decls: &[Decl::MinWidth(Len::Px(120.0))] };

/// `.vd-select[aria-expanded="true"]`
pub const VD_SELECT_IS_EXPANDED: Rule = Rule {
    selector: ".vd-select[aria-expanded=\"true\"]",
    decls: &[Decl::Background(Paint::Token(ColorToken::Hover))],
};

/// `.vd-modal__file`
pub const VD_MODAL_FILE: Rule = Rule { selector: ".vd-modal__file", decls: &[Decl::FontWeight(500)] };

/// `.vd-modal__detail small`
pub const VD_MODAL_DETAIL_SMALL: Rule = Rule {
    selector: ".vd-modal__detail small",
    decls: &[Decl::Color(Paint::Token(ColorToken::TextMuted)), Decl::FontSize(12.0), Decl::LineHeight(16.0)],
};

/// `.vd-modal p.vd-modal__hint`
pub const VD_MODAL_HINT: Rule = Rule {
    selector: ".vd-modal p.vd-modal__hint",
    decls: &[Decl::MarginBottom(Len::Px(0.0)), Decl::FontSize(12.0), Decl::LineHeight(16.0)],
};

/// `.vd-toastzone`: the width is 380 px, but never more than the window less 32 px
pub const VD_TOASTZONE: Rule = Rule {
    selector: ".vd-toastzone",
    decls: &[
        Decl::Right(Len::Px(16.0)),
        Decl::Bottom(Len::Px(STATUSBAR_H + 24.0)),
        Decl::Width(Len::Px(380.0)),
        Decl::MaxWidth(Len::Offset { percent: 100.0, px: -32.0 }),
        Decl::Gap(8.0),
    ],
};

/// The place of the go-to popover (inline style of `bars.tsx` `GoToPopover`)
pub const VD_GOTO_POPOVER: Rule = Rule { selector: ".vd-popover[goto]", decls: &[Decl::Top(Len::Px(8.0))] };

/// The unticked square of `.vd-check input`: the browser draws it, so it is given the input border of the design
pub const VD_CHECK_BOX: Rule = Rule {
    selector: ".vd-check input[box]",
    decls: &[
        Decl::Radius([RADIUS_XS, RADIUS_XS, RADIUS_XS, RADIUS_XS]),
        Decl::Border(Some(Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::BorderStrong) })),
        Decl::Background(Paint::Token(ColorToken::Topbar)),
    ],
};

/// The eye of the badge (`view-only-badge.tsx`, `size={12}`)
pub const VD_BADGE_ICON: Rule =
    Rule { selector: ".vd-badge .vd-icon", decls: &[Decl::Width(Len::Px(12.0)), Decl::Height(Len::Px(12.0))] };

/// The cross of a toast (`bars.tsx`, `size={14}`)
pub const VD_TOAST_CLOSE_ICON: Rule =
    Rule { selector: ".vd-toast__close .vd-icon", decls: &[Decl::Width(Len::Px(14.0)), Decl::Height(Len::Px(14.0))] };
