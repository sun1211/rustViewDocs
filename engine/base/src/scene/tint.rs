//! Colour emphases of slide shapes: the paints of an item recoloured by the shape's animation tints
//! (`$SRC` `scene/tint.ts`). Pictures keep their pixels.

use super::{ItemKind, Paint, SceneItem, Tint, TintOp, TintParts};
use crate::color;

/// One colour after a tint: mixed by `f` towards the tint colour, its grey or its complement.
#[must_use]
pub fn recolor(value: &str, tint: &Tint) -> String {
    let is_hex = |c: &str| {
        let digits = c.strip_prefix('#').unwrap_or_default();
        matches!(digits.len(), 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit())
    };
    // Only hex colours are recoloured; the alpha byte is kept
    let (Some(base), Some(alpha), true) = (value.get(..7), value.get(7..), is_hex(value)) else {
        return value.to_owned();
    };
    let base = base.to_ascii_lowercase();
    let f = if tint.f.is_finite() { tint.f.clamp(0.0, 1.0) } else { 0.0 };
    let [r, g, b] = color::rgb(&base);
    // What the colour is mixed towards
    let towards = match tint.op {
        // Grey keeps the Rec. 601 luma
        TintOp::Gray => {
            let l = 0.299 * r + 0.587 * g + 0.114 * b;
            color::to_hex(l, l, l)
        }
        TintOp::Invert => color::to_hex(255.0 - r, 255.0 - g, 255.0 - b),
        TintOp::To => match tint.color.as_deref().filter(|c| is_hex(c)) {
            Some(to) => to.get(..7).unwrap_or(&base).to_owned(),
            None => base.clone(),
        },
    };
    format!("{}{alpha}", color::mix(&base, &towards, f))
}

/// The item with each paint of the named parts recoloured by the tints in order.
#[must_use]
pub fn tint_item(item: &SceneItem, tints: &[Tint]) -> SceneItem {
    let on = |part: TintParts, value: &str| {
        let covers = |t: &&Tint| t.parts == TintParts::All || t.parts == part;
        tints.iter().filter(covers).fold(value.to_owned(), |c, t| recolor(&c, t))
    };
    // Gradients recolour each stop
    // Fills may be a colour or a gradient
    let fill = |paint: &mut Option<Paint>| match paint {
        Some(Paint::Color(c)) => *c = on(TintParts::Fill, c),
        Some(Paint::Gradient(g)) => g.stops.iter_mut().for_each(|s| s.color = on(TintParts::Fill, &s.color)),
        None => {}
    };
    // Outlines take the line tints
    let stroke = |value: &mut Option<String>| *value = value.as_deref().map(|c| on(TintParts::Line, c));
    let mut out = item.clone();
    // Each kind has its own paints; pictures keep their pixels
    match &mut out.kind {
        ItemKind::Rect(r) => {
            fill(&mut r.fill);
            stroke(&mut r.stroke);
        }
        ItemKind::Path(p) => {
            fill(&mut p.fill);
            stroke(&mut p.stroke);
        }
        ItemKind::Line(l) => l.color = on(TintParts::Line, &l.color),
        ItemKind::Text(t) => t.color = on(TintParts::Text, &t.color),
        ItemKind::Image(_) => {}
    }
    out
}
