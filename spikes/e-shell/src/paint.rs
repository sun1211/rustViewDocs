//! The drawing each §21.3 row needs: floating panels, the brand gradient pill, device-pixel hairlines, the focus
//! ring, text styles with tracking, tabular digits and ellipsis.

use crate::fonts::medium;
use crate::theme::Theme;
use eframe::egui::epaint::{Mesh, Shadow};
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2,
};

/// A rectangle moved to whole device pixels.
pub fn snap(r: Rect, ppp: f32) -> Rect {
    let s = |v: f32| (v * ppp).round() / ppp;
    Rect::from_min_max(pos2(s(r.min.x), s(r.min.y)), pos2(s(r.max.x), s(r.max.y)))
}

/// A border exactly `max(1, floor(ppp))` device pixels wide, inside the rectangle (CSS 1px on screen).
pub fn hairline(p: &Painter, r: Rect, radius: f32, color: Color32) {
    let ppp = p.pixels_per_point();
    let width = ppp.floor().max(1.0) / ppp;
    p.rect_stroke(
        snap(r, ppp),
        CornerRadius::same(radius.min(255.0) as u8),
        Stroke::new(width, color),
        StrokeKind::Inside,
    );
}

/// Named shadows of the design: (y offset, blur, alpha) layers over the ink colour.
pub fn shadow(p: &Painter, r: Rect, radius: f32, layers: &[(i8, u8, u8)]) {
    for (y, blur, alpha) in layers {
        let s = Shadow {
            offset: [0, *y],
            blur: *blur,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(18, 20, 28, *alpha),
        };
        p.add(s.as_shape(r, CornerRadius::same(radius.min(255.0) as u8)));
    }
}
/// `shadow-card`: 0 1px 2px 4 %, 0 6px 20px 6 %.
pub const CARD: [(i8, u8, u8); 2] = [(1, 2, 10), (6, 20, 15)];
/// `shadow-page`: 0 1px 2px 8 %, 0 4px 14px 8 %.
pub const PAGE: [(i8, u8, u8); 2] = [(1, 2, 20), (4, 14, 20)];
/// `shadow-popover`: 0 8px 28px 15 %.
pub const POPOVER: [(i8, u8, u8); 1] = [(8, 28, 38)];
/// `shadow-modal`: 0 20px 60px 25 %.
pub const MODAL: [(i8, u8, u8); 1] = [(20, 60, 64)];

/// A floating panel: shadow, fill, hairline.
pub fn panel(p: &Painter, theme: &Theme, r: Rect, radius: f32, fill: &str) {
    shadow(p, r, radius, &CARD);
    p.rect_filled(snap(r, p.pixels_per_point()), CornerRadius::same(radius.min(255.0) as u8), theme.color(fill));
    hairline(p, r, radius, theme.color("border"));
}

/// The brand gradient (110°, rose 0 %, violet 45 %, sky 100 %) clipped to a pill, with a one-pixel feathered edge.
pub fn gradient_pill(p: &Painter, theme: &Theme, r: Rect) {
    const COLUMNS: usize = 96;
    let radius = r.height() / 2.0;
    let stops = [(0.0, theme.color("hue-rose")), (0.45, theme.color("hue-violet")), (1.0, theme.color("hue-sky"))];
    // CSS gradient line of 110°: direction (sin, -cos), length |w·sin| + |h·cos|
    let angle = 110.0f32.to_radians();
    let dir = vec2(angle.sin(), -angle.cos());
    let len = (r.width() * dir.x).abs() + (r.height() * dir.y).abs();
    let color = |q: Pos2| {
        let t = (((q - r.center()).dot(dir)) / len + 0.5).clamp(0.0, 1.0);
        let (a, b) = if t < stops[1].0 { (stops[0], stops[1]) } else { (stops[1], stops[2]) };
        a.1.lerp_to_gamma(b.1, (t - a.0) / (b.0 - a.0))
    };
    // Half the height of the pill at x
    let half = |x: f32| {
        let d = (r.left() + radius - x).max(x - (r.right() - radius)).max(0.0);
        (radius * radius - d * d).max(0.0).sqrt()
    };
    // The outline, top edge left to right and back along the bottom; columns are denser near the round ends
    let xs: Vec<f32> = (0..=COLUMNS)
        .map(|i| r.left() + r.width() * (1.0 - (std::f32::consts::PI * i as f32 / COLUMNS as f32).cos()) / 2.0)
        .collect();
    let top = xs.iter().map(|x| pos2(*x, r.center().y - half(*x)));
    let bottom = xs.iter().rev().map(|x| pos2(*x, r.center().y + half(*x)));
    let outline: Vec<Pos2> = top.chain(bottom).collect();
    let feather = 0.5 / p.pixels_per_point();
    let mut mesh = Mesh::default();
    // Body: a strip between the two edges
    for x in &xs {
        let h = (half(*x) - feather).max(0.0);
        for y in [r.center().y - h, r.center().y + h] {
            mesh.colored_vertex(pos2(*x, y), color(pos2(*x, y)));
        }
    }
    for i in 0..COLUMNS as u32 {
        mesh.add_triangle(i * 2, i * 2 + 1, i * 2 + 2);
        mesh.add_triangle(i * 2 + 1, i * 2 + 3, i * 2 + 2);
    }
    // Edge: from the colour just inside to transparent just outside
    let base = mesh.vertices.len() as u32;
    for q in &outline {
        let n = (*q - pos2(q.x.clamp(r.left() + radius, r.right() - radius), r.center().y)).normalized();
        mesh.colored_vertex(*q - n * feather, color(*q));
        mesh.colored_vertex(*q + n * feather, Color32::TRANSPARENT);
    }
    let n = outline.len() as u32;
    for i in 0..n {
        let (a, b) = (base + i * 2, base + (i + 1) % n * 2);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(a + 1, b + 1, b);
    }
    p.add(Shape::mesh(mesh));
}

/// 2 px accent ring, 2 px away from the control.
pub fn focus_ring(p: &Painter, theme: &Theme, r: Rect, radius: f32) {
    let out = r.expand(2.0);
    p.rect_stroke(
        snap(out, p.pixels_per_point()),
        CornerRadius::same((radius + 2.0) as u8),
        Stroke::new(2.0, theme.color("accent")),
        StrokeKind::Outside,
    );
}

/// A text style of the design.
#[derive(Clone, Copy)]
pub struct Style {
    pub size: f32,
    pub medium: bool,
    /// Extra letter spacing in points (display text is -0.01 em).
    pub tracking: f32,
}
pub const BODY: Style = Style { size: 14.0, medium: false, tracking: 0.0 };
pub const LABEL: Style = Style { size: 13.0, medium: true, tracking: 0.0 };
pub const SMALL: Style = Style { size: 12.0, medium: false, tracking: 0.0 };
pub const BADGE: Style = Style { size: 12.0, medium: true, tracking: 0.0 };
pub const TITLE: Style = Style { size: 16.0, medium: true, tracking: 0.0 };
pub const DISPLAY: Style = Style { size: 24.0, medium: false, tracking: -0.24 };

impl Style {
    pub fn font(self) -> FontId {
        FontId::new(self.size, if self.medium { medium() } else { FontFamily::Proportional })
    }
}

/// One line of text placed by `anchor`; returns its rectangle.
pub fn text(p: &Painter, pos: Pos2, anchor: Align2, s: &str, style: Style, color: Color32) -> Rect {
    let format =
        TextFormat { font_id: style.font(), color, extra_letter_spacing: style.tracking, ..Default::default() };
    let galley = p.layout_job(LayoutJob::single_section(s.to_owned(), format));
    let r = anchor.anchor_size(pos, galley.size());
    p.galley(r.min, galley, color);
    r
}

/// One line cut with "…" at `width`; returns its rectangle and whether it was cut (the caller shows a tooltip then).
pub fn elided(p: &Painter, left_center: Pos2, width: f32, s: &str, style: Style, color: Color32) -> (Rect, bool) {
    let format = TextFormat { font_id: style.font(), color, ..Default::default() };
    let mut job = LayoutJob::single_section(s.to_owned(), format);
    job.wrap = TextWrapping { max_width: width, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let galley = p.layout_job(job);
    let r = Align2::LEFT_CENTER.anchor_size(left_center, galley.size());
    let cut = galley.elided;
    p.galley(r.min, galley, color);
    (r, cut)
}

/// Digits in cells as wide as the widest digit, so counters do not move when a number changes.
pub fn tabular(p: &Painter, right_center: Pos2, s: &str, style: Style, color: Color32) -> Rect {
    let width = |c: char| p.layout_no_wrap(c.to_string(), style.font(), color).size().x;
    let cell = ('0'..='9').map(width).fold(0.0f32, f32::max);
    let mut x = right_center.x;
    for c in s.chars().rev() {
        let w = if c.is_ascii_digit() { cell } else { width(c) };
        text(p, pos2(x - w / 2.0, right_center.y), Align2::CENTER_CENTER, &c.to_string(), style, color);
        x -= w;
    }
    Rect::from_min_max(
        pos2(x, right_center.y - style.size / 2.0),
        pos2(right_center.x, right_center.y + style.size / 2.0),
    )
}
