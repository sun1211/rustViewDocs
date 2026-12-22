//! The Word screen of `$SRC` at 1280 × 828 (`word-single.*.png`), painted with design tokens, plus the overflow
//! menu, the password dialog, a spinner and the loading bar for the screenshot states.

use crate::paint::*;
use crate::theme::Theme;
use eframe::egui::{self, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, TextureHandle, pos2, vec2};
use std::time::Duration;

/// What is shown on top of the plain screen.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Overlay {
    #[default]
    None,
    Menu,
    Dialog,
    /// The empty state: the 24/400 display headline.
    Empty,
    /// Spinner in a pending tab and the loading bar: animates, so it needs frames.
    Busy,
}

#[derive(Default)]
pub struct Screen {
    pub overlay: Overlay,
    pub reduced_motion: bool,
    /// Seconds since a refused page number: the input shakes for 150 ms.
    pub shake_from: Option<f64>,
}

const FILE_NAME: &str = "Quarterly budget forecast and committee review.docx";

#[derive(Clone, Copy)]
enum Icon {
    Menu,
    File,
    Close,
    Plus,
    Minus,
    Left,
    Right,
    Down,
    Search,
    Full,
    More,
    Eye,
}

/// 20 px line icons with a 1.5 px stroke, centred on `c`.
fn icon(p: &Painter, c: Pos2, kind: Icon, color: Color32) {
    let s = Stroke::new(1.5, color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([c + vec2(a.0, a.1), c + vec2(b.0, b.1)], s);
    };
    match kind {
        Icon::Menu => [-5.0, 0.0, 5.0].iter().for_each(|y| line((-7.0, *y), (7.0, *y))),
        Icon::File => {
            line((-5.0, -7.0), (2.0, -7.0));
            line((2.0, -7.0), (6.0, -3.0));
            line((6.0, -3.0), (6.0, 7.0));
            line((6.0, 7.0), (-5.0, 7.0));
            line((-5.0, 7.0), (-5.0, -7.0));
            line((-2.0, 0.0), (3.0, 0.0));
            line((-2.0, 3.5), (3.0, 3.5));
        }
        Icon::Close => {
            line((-4.0, -4.0), (4.0, 4.0));
            line((-4.0, 4.0), (4.0, -4.0));
        }
        Icon::Plus => {
            line((-6.0, 0.0), (6.0, 0.0));
            line((0.0, -6.0), (0.0, 6.0));
        }
        Icon::Minus => line((-6.0, 0.0), (6.0, 0.0)),
        Icon::Left => {
            line((3.0, -6.0), (-3.0, 0.0));
            line((-3.0, 0.0), (3.0, 6.0));
        }
        Icon::Right => {
            line((-3.0, -6.0), (3.0, 0.0));
            line((3.0, 0.0), (-3.0, 6.0));
        }
        Icon::Down => {
            line((-4.0, -2.0), (0.0, 2.0));
            line((0.0, 2.0), (4.0, -2.0));
        }
        Icon::Search => {
            p.circle_stroke(c + vec2(-1.5, -1.5), 5.5, s);
            line((2.5, 2.5), (7.0, 7.0));
        }
        Icon::Full => {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                line((7.0 * x, 7.0 * y), (3.0 * x, 7.0 * y));
                line((7.0 * x, 7.0 * y), (7.0 * x, 3.0 * y));
            }
        }
        Icon::More => [-6.0, 0.0, 6.0].iter().for_each(|x| {
            p.circle_filled(c + vec2(*x, 0.0), 1.5, color);
        }),
        Icon::Eye => {
            p.add(egui::epaint::EllipseShape::stroke(c, vec2(5.5, 3.5), Stroke::new(1.2, color)));
            p.circle_stroke(c, 1.5, Stroke::new(1.2, color));
        }
    }
}

impl Screen {
    pub fn show(&mut self, ui: &mut egui::Ui, theme: &Theme, page: Option<&TextureHandle>) {
        let full = ui.max_rect();
        let p = ui.painter().clone();
        let now = ui.input(|i| i.time);
        p.rect_filled(full, CornerRadius::ZERO, theme.color("canvas"));
        let (muted, ink) = (theme.color("text-muted"), theme.color("text"));
        let (radius_lg, radius_md, pill) = (theme.px("radius-lg"), theme.px("radius-md"), theme.px("radius-pill"));

        // Document tabs: the active one carries the brand gradient; text on it is `on-brand`
        let tab = Rect::from_min_size(full.min + vec2(8.0, 8.0), vec2(181.0, theme.px("control")));
        shadow(&p, tab, 20.0, &CARD);
        gradient_pill(&p, theme, tab);
        let on_brand = theme.color("on-brand");
        icon(&p, pos2(tab.left() + 24.0, tab.center().y), Icon::File, on_brand);
        let name_width = tab.width() - 40.0 - 40.0;
        let (tab_name, cut) =
            elided(&p, pos2(tab.left() + 41.0, tab.center().y), name_width, FILE_NAME, LABEL, on_brand);
        if cut {
            ui.interact(tab_name, ui.scope_id().with("tab-name"), egui::Sense::hover()).on_hover_text(FILE_NAME);
        }
        icon(&p, pos2(tab.right() - 21.0, tab.center().y), Icon::Close, on_brand);
        let plus = Rect::from_min_size(pos2(tab.right() + 6.0, tab.top()), vec2(40.0, 40.0));
        panel(&p, theme, plus, pill, "topbar");
        // Hover fill fades in over 120 ms (design: 100-150 ms); reduced motion jumps to the end state
        let over = ui.interact(plus, ui.scope_id().with("plus"), egui::Sense::hover()).hovered();
        let time = if self.reduced_motion { 0.0 } else { 0.12 };
        let t = ui.ctx().animate_bool_with_time(ui.scope_id().with("plus-fade"), over, time);
        p.rect_filled(plus, CornerRadius::same(20), theme.color("hover").gamma_multiply(t));
        icon(&p, plus.center(), Icon::Plus, muted);
        if self.overlay == Overlay::Busy {
            let pending = Rect::from_min_size(pos2(plus.right() + 6.0, tab.top()), vec2(150.0, 40.0));
            panel(&p, theme, pending, pill, "topbar");
            self.spinner(ui, theme, pos2(pending.left() + 22.0, pending.center().y), now);
            text(&p, pos2(pending.left() + 38.0, pending.center().y), Align2::LEFT_CENTER, "Opening…", LABEL, muted);
        }

        // Top bar
        let top = Rect::from_min_size(full.min + vec2(8.0, 56.0), vec2(full.width() - 16.0, theme.px("topbar-h")));
        panel(&p, theme, top, radius_lg, "topbar");
        let mid = top.center().y;
        let toggle = Rect::from_center_size(pos2(top.left() + 30.0, mid), vec2(40.0, 40.0));
        p.rect_filled(toggle, CornerRadius::same(radius_md as u8), theme.color("accent-tint"));
        icon(&p, toggle.center(), Icon::Menu, theme.color("accent"));
        icon(&p, pos2(top.left() + 72.0, mid), Icon::File, ink);
        let (name, cut) = elided(&p, pos2(top.left() + 90.0, mid), 180.0, FILE_NAME, LABEL, ink);
        if cut {
            ui.interact(name, ui.scope_id().with("name"), egui::Sense::hover()).on_hover_text(FILE_NAME);
        }
        let badge = Rect::from_min_size(pos2(name.right() + 8.0, mid - 12.0), vec2(94.0, 24.0));
        hairline(&p, badge, 12.0, theme.color("border"));
        icon(&p, pos2(badge.left() + 16.0, mid), Icon::Eye, muted);
        text(&p, pos2(badge.left() + 27.0, mid), Align2::LEFT_CENTER, "View only", BADGE, muted);
        // Right side, placed as in the v1.0 picture
        let x = |from_right: f32| pos2(top.right() - from_right, mid);
        icon(&p, x(522.0), Icon::Left, muted);
        let shake = self.shake_offset(ui, now);
        let input = Rect::from_center_size(x(477.0) + vec2(shake, 0.0), vec2(48.0, 32.0));
        let border = if self.shake_from.is_some() { "danger" } else { "border-strong" };
        hairline(&p, input, theme.px("radius-sm"), theme.color(border));
        text(&p, input.center(), Align2::CENTER_CENTER, "1", LABEL, ink);
        text(&p, x(439.0), Align2::CENTER_CENTER, "/ 9", BODY, muted);
        icon(&p, x(404.0), Icon::Right, muted);
        p.vline(top.right() - 376.0, mid - 10.0..=mid + 10.0, Stroke::new(1.0, theme.color("border")));
        icon(&p, x(347.0), Icon::Minus, muted);
        text(&p, x(284.0), Align2::CENTER_CENTER, "Fit width", LABEL, ink);
        icon(&p, x(248.0), Icon::Down, muted);
        icon(&p, x(218.0), Icon::Plus, muted);
        text(&p, x(176.0), Align2::CENTER_CENTER, "Fit", LABEL, ink);
        icon(&p, x(156.0), Icon::Down, muted);
        icon(&p, x(118.0), Icon::Search, muted);
        icon(&p, x(74.0), Icon::Full, muted);
        icon(&p, x(30.0), Icon::More, muted);
        focus_ring(&p, theme, Rect::from_center_size(x(118.0), vec2(40.0, 40.0)), radius_md);

        // Status bar
        let status = Rect::from_min_max(
            pos2(full.left() + 8.0, full.bottom() - 8.0 - theme.px("statusbar-h")),
            full.max - vec2(8.0, 8.0),
        );
        panel(&p, theme, status, pill, "topbar");
        text(&p, pos2(status.left() + 15.0, status.center().y), Align2::LEFT_CENTER, "Page 1 of 9", SMALL, muted);
        let pct = tabular(&p, pos2(status.right() - 15.0, status.center().y), "93%", SMALL, muted);
        text(&p, pos2(pct.left() - 16.0, status.center().y), Align2::RIGHT_CENTER, "Single page", SMALL, muted);

        // Sidebar card with its segmented control and thumbnails
        let side = Rect::from_min_max(
            pos2(full.left() + 9.0, top.bottom() + 8.0),
            pos2(full.left() + 9.0 + theme.px("sidebar-w") - 2.0, status.top() - 8.0),
        );
        panel(&p, theme, side, radius_lg, "sidebar");
        let seg = Rect::from_min_size(side.min + vec2(12.0, 9.0), vec2(side.width() - 22.0, 40.0));
        p.rect_filled(seg, CornerRadius::same(20), theme.color("hover"));
        let on = Rect::from_min_size(seg.min + vec2(4.0, 4.0), vec2(103.0, 32.0));
        shadow(&p, on, 16.0, &CARD);
        p.rect_filled(on, CornerRadius::same(16), theme.color("topbar"));
        text(&p, on.center(), Align2::CENTER_CENTER, "Thumbs", LABEL, theme.color("accent"));
        text(&p, pos2(seg.right() - 55.0, seg.center().y), Align2::CENTER_CENTER, "Outline", LABEL, muted);
        let clip =
            p.with_clip_rect(Rect::from_min_max(pos2(side.left(), seg.bottom() + 6.0), side.max - vec2(1.0, 1.0)));
        for i in 0..3 {
            let thumb = Rect::from_min_size(
                pos2(side.left() + 51.0, seg.bottom() + 17.0 + i as f32 * 196.0),
                vec2(120.0, 155.0),
            );
            if i == 0 {
                clip.rect_filled(
                    Rect::from_min_max(thumb.min - vec2(34.0, 4.0), thumb.max + vec2(34.0, 27.0)),
                    CornerRadius::same(radius_md as u8),
                    theme.color("accent-tint"),
                );
                clip.rect_stroke(
                    thumb.expand(1.0),
                    CornerRadius::same(4),
                    Stroke::new(2.0, theme.color("accent")),
                    egui::StrokeKind::Outside,
                );
            }
            shadow(&clip, thumb, 4.0, &PAGE);
            draw_page(&clip, theme, thumb, page);
            let color = if i == 0 { theme.color("accent") } else { muted };
            text(
                &clip,
                pos2(thumb.center().x, thumb.bottom() + 12.0),
                Align2::CENTER_CENTER,
                &(i + 1).to_string(),
                BADGE,
                color,
            );
        }

        // The page on the canvas
        let area = p.with_clip_rect(Rect::from_min_max(
            pos2(side.right() + 2.0, top.bottom() + 2.0),
            pos2(full.right(), status.top() - 2.0),
        ));
        let sheet = Rect::from_min_size(pos2(full.left() + 376.0, top.bottom() + 16.0), vec2(762.0, 986.0));
        shadow(&area, sheet, 4.0, &PAGE);
        draw_page(&area, theme, sheet, page);

        match self.overlay {
            Overlay::Menu => menu(&p, theme, x(30.0) + vec2(20.0, 30.0)),
            Overlay::Dialog => dialog(&p, theme, full),
            Overlay::Empty => empty(
                &p,
                theme,
                Rect::from_min_max(pos2(full.left(), top.bottom() + 1.0), pos2(full.right(), status.top() - 1.0)),
            ),
            Overlay::Busy => self.loading_bar(
                ui,
                theme,
                Rect::from_min_max(pos2(top.left() + 20.0, top.bottom() - 4.0), pos2(top.right() - 20.0, top.bottom())),
                now,
            ),
            Overlay::None => {}
        }
    }

    /// Offset of the shaking input; asks for the next frame only while the 150 ms last.
    fn shake_offset(&mut self, ui: &egui::Ui, now: f64) -> f32 {
        let Some(from) = self.shake_from else { return 0.0 };
        let t = ((now - from) / 0.150) as f32;
        if self.reduced_motion || t >= 1.0 {
            return 0.0;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(16));
        // -3 px at a quarter, +3 px at three quarters
        -3.0 * (t * std::f32::consts::TAU).sin()
    }

    /// A 14 px ring with one accent quarter, one turn per 800 ms.
    fn spinner(&self, ui: &egui::Ui, theme: &Theme, c: Pos2, now: f64) {
        let turn = if self.reduced_motion { 0.0 } else { (now / 0.8).fract() as f32 };
        ui.painter().circle_stroke(c, 6.0, Stroke::new(2.0, theme.color("border-strong")));
        let arc: Vec<Pos2> = (0..=8)
            .map(|i| {
                let a = (turn + i as f32 / 32.0) * std::f32::consts::TAU;
                c + 6.0 * vec2(a.cos(), a.sin())
            })
            .collect();
        ui.painter().add(egui::Shape::line(arc, Stroke::new(2.0, theme.color("accent"))));
        if !self.reduced_motion {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
    }

    fn loading_bar(&self, ui: &egui::Ui, theme: &Theme, track: Rect, now: f64) {
        let at = if self.reduced_motion { 0.35 } else { (now / 1.4).fract() as f32 };
        let bar = Rect::from_min_size(
            pos2(track.left() + at * (track.width() - 280.0), track.top()),
            vec2(280.0, theme.px("progress-h")),
        );
        gradient_pill(ui.painter(), theme, bar);
        if !self.reduced_motion {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
    }
}

fn draw_page(p: &Painter, theme: &Theme, r: Rect, page: Option<&TextureHandle>) {
    let r = snap(r, p.pixels_per_point());
    p.rect_filled(r, CornerRadius::same(theme.px("radius-xs") as u8), theme.color("page"));
    if let Some(t) = page {
        p.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    }
}

fn menu(p: &Painter, theme: &Theme, top_right: Pos2) {
    let items = ["Open file…", "Document info", "Keyboard shortcuts", "Settings…", "Close document"];
    let r = Rect::from_min_size(top_right - vec2(248.0, 0.0), vec2(248.0, items.len() as f32 * 36.0 + 12.0));
    let radius = theme.px("radius-md");
    shadow(p, r, radius, &POPOVER);
    p.rect_filled(r, CornerRadius::same(radius as u8), theme.color("topbar"));
    hairline(p, r, radius, theme.color("border"));
    for (i, item) in items.iter().enumerate() {
        let row = Rect::from_min_size(r.min + vec2(6.0, 6.0 + i as f32 * 36.0), vec2(236.0, 36.0));
        if i == 1 {
            p.rect_filled(row, CornerRadius::same(theme.px("radius-sm") as u8), theme.color("hover"));
        }
        text(p, pos2(row.left() + 12.0, row.center().y), Align2::LEFT_CENTER, item, BODY, theme.color("text"));
    }
}

fn dialog(p: &Painter, theme: &Theme, full: Rect) {
    p.rect_filled(full, CornerRadius::ZERO, theme.color("scrim"));
    let r = Rect::from_center_size(full.center(), vec2(380.0, 232.0));
    let radius = theme.px("radius-xl");
    shadow(p, r, radius, &MODAL);
    p.rect_filled(r, CornerRadius::same(radius as u8), theme.color("topbar"));
    hairline(p, r, radius, theme.color("border"));
    let (ink, muted) = (theme.color("text"), theme.color("text-muted"));
    let at = |x: f32, y: f32| r.min + vec2(x, y);
    text(p, at(28.0, 28.0), Align2::LEFT_TOP, "Password required", TITLE, ink);
    text(p, at(28.0, 56.0), Align2::LEFT_TOP, "This file is protected.", BODY, muted);
    let input = Rect::from_min_size(at(28.0, 92.0), vec2(324.0, 40.0));
    hairline(p, input, theme.px("radius-md"), theme.color("border-strong"));
    focus_ring(p, theme, input, theme.px("radius-md"));
    text(p, pos2(input.left() + 14.0, input.center().y), Align2::LEFT_CENTER, "••••••••", BODY, ink);
    for (label, x, primary) in [("Cancel", 172.0, false), ("Open", 266.0, true)] {
        let button = Rect::from_min_size(at(x, 168.0), vec2(86.0, 36.0));
        if primary {
            p.rect_filled(button, CornerRadius::same(12), theme.color("action"));
        } else {
            hairline(p, button, 12.0, theme.color("border"));
        }
        let color = theme.color(if primary { "on-action" } else { "text" });
        text(p, button.center(), Align2::CENTER_CENTER, label, LABEL, color);
    }
}

fn empty(p: &Painter, theme: &Theme, r: Rect) {
    p.rect_filled(r, CornerRadius::ZERO, theme.color("canvas"));
    let c = r.center();
    text(p, c - vec2(0.0, 24.0), Align2::CENTER_CENTER, "This file can't be opened.", DISPLAY, theme.color("text"));
    text(
        p,
        c + vec2(0.0, 12.0),
        Align2::CENTER_CENTER,
        "Drop a file here or open one",
        BODY,
        theme.color("text-muted"),
    );
    let button = Rect::from_center_size(c + vec2(0.0, 60.0), vec2(108.0, 36.0));
    p.rect_filled(button, CornerRadius::same(theme.px("radius-md") as u8), theme.color("action"));
    text(p, button.center(), Align2::CENTER_CENTER, "Open file", LABEL, theme.color("on-action"));
}
