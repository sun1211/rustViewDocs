//! Rules of `$SRC` `packages/ui-dom/src/styles/viewdocs.css` that the design file does not have: the app needed them
//! where the design shows a single state or no place at all. They are not in `RULES`, which mirrors the design.

use super::{Decl, Font, Len, Paint, Rule};
use crate::theme::{ColorToken, RADIUS_PILL, STATUSBAR_H, Z_POPOVER, Z_TOAST};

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
