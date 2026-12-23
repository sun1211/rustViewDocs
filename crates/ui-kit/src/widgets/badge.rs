//! ViewOnlyBadge (design "ViewOnlyBadge"): the file name always carries "View only". Port of `$SRC`
//! `components/view-only-badge.tsx`.

use eframe::egui::{Pos2, Rect, Response, Sense, Ui, Vec2, accesskit};
use vd_kernel::i18n::t;

use super::paint::{self, font_of, ink, px};
use super::{Look, TestId, tooltip};
use crate::icons::{self, IconName};
use crate::style::{VD_BADGE, VD_BADGE_ICON};

/// Draws the grey pill with the eye; its tooltip says why there is no edit or save.
pub fn view_only_badge(ui: &mut Ui, look: Look) -> Response {
    // The text is the catalog's
    let color = ink(look, &VD_BADGE);
    let name = t("ui.view-only", &[]);
    let label = paint::line(ui, &name, font_of(&VD_BADGE), color);
    // Eye, gap and text between the paddings
    let [_, right, _, left] = VD_BADGE.padding().unwrap_or_default();
    let glyph = px(VD_BADGE_ICON.width());
    let edge = paint::border(look, &VD_BADGE).width;
    let width = 2.0 * edge + left + glyph + paint::gap(&VD_BADGE) + label.size().x + right;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, px(VD_BADGE.height())), Sense::hover());
    paint::card(ui.painter(), look, rect, &VD_BADGE);
    // Eye first, then the words
    let eye =
        Rect::from_center_size(Pos2::new(rect.min.x + edge + left + glyph / 2.0, rect.center().y), Vec2::splat(glyph));
    icons::paint(ui.painter(), eye, glyph, color, IconName::Eye);
    let at = Pos2::new(eye.max.x + paint::gap(&VD_BADGE), rect.center().y - label.size().y / 2.0);
    ui.painter().galley(at, label, color);
    let hint = t("ui.view-only-hint", &[]);
    paint::describe(&response, &TestId::from("view-only-badge"), accesskit::Role::Label, &name, |node| {
        node.set_description(hint.as_str());
    });
    tooltip(ui, look, &response, &hint, None);
    response
}
