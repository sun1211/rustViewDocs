//! The rules that apply to one element, read the way CSS cascades: a later rule wins.

use eframe::egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Vec2, vec2};

use super::Look;
use crate::fonts::medium;
use crate::style::{Decl, Flex, Font, Len, Line, Paint, Rule};
use crate::theme::{OPAQUE, PERCENT, ShadowLayer, UI_BODY, UI_LABEL};

/// Body text, for an element whose rules set no font.
const BODY: Font =
    Font { italic: false, weight: UI_BODY.weight, size: UI_BODY.size, line: UI_BODY.line, mono: UI_BODY.mono };

/// Rules in the order they apply.
#[derive(Debug, Clone, Default)]
pub(crate) struct Css(Vec<&'static Rule>);

impl Css {
    pub fn new(rules: &[&'static Rule]) -> Self {
        Self(rules.to_vec())
    }

    /// Adds a state variant while the state holds.
    pub fn when(mut self, holds: bool, rule: &'static Rule) -> Self {
        // A later rule wins, so the order of the calls is that of the stylesheet
        if holds {
            self.0.push(rule);
        }
        self
    }

    /// Adds all rules of another element state while it holds.
    pub fn with(mut self, holds: bool, more: &Css) -> Self {
        // Later rules win, as in CSS
        if holds {
            self.0.extend(&more.0);
        }
        self
    }

    /// The winning value of one property.
    fn find<T>(&self, get: fn(&Rule) -> Option<T>) -> Option<T> {
        self.0.iter().rev().find_map(|rule| get(rule))
    }

    pub fn width(&self) -> f32 {
        px(self.find(Rule::width))
    }

    pub fn min_width(&self) -> f32 {
        px(self.find(Rule::min_width))
    }

    /// The width in a parent that is `parent` wide.
    pub fn width_in(&self, parent: f32) -> f32 {
        px_in(self.find(Rule::width), parent)
    }

    /// The widest the element may be in a parent of that width.
    pub fn max_width_in(&self, parent: f32) -> f32 {
        px_in(self.find(Rule::max_width), parent)
    }

    pub fn min_height(&self) -> f32 {
        px(self.find(Rule::min_height))
    }

    pub fn max_height(&self) -> f32 {
        px(self.find(Rule::max_height))
    }

    /// The width a flex item starts from before it shrinks or grows.
    pub fn basis(&self) -> f32 {
        // `flex: 0 1 220px`: the last part is where it starts from
        // Shorthand of three values: grow, shrink, basis
        match self.find(Rule::flex) {
            Some(Flex::Basis { px, .. }) => px,
            _ => 0.0,
        }
    }

    /// The smallest column of an auto-filling grid.
    pub fn column_min(&self) -> f32 {
        self.find(Rule::grid_column_min).unwrap_or_default()
    }

    pub fn height(&self) -> f32 {
        px(self.find(Rule::height))
    }

    pub fn size(&self) -> Vec2 {
        vec2(self.width(), self.height())
    }

    pub fn gap(&self) -> f32 {
        self.find(Rule::gap).unwrap_or_default()
    }

    pub fn margin_top(&self) -> f32 {
        self.find(Rule::margin_top).map_or(self.margin()[0], |side| px(Some(side)))
    }

    pub fn margin_bottom(&self) -> f32 {
        self.find(Rule::margin_bottom).map_or(self.margin()[2], |side| px(Some(side)))
    }

    pub fn margin_left(&self) -> f32 {
        self.find(Rule::margin_left).map_or(self.margin()[3], |side| px(Some(side)))
    }

    pub fn margin_right(&self) -> f32 {
        self.find(Rule::margin_right).map_or(self.margin()[1], |side| px(Some(side)))
    }

    /// Outer space: top, right, bottom, left.
    pub fn margin(&self) -> [f32; 4] {
        self.find(Rule::margin).map_or([0.0; 4], |sides| sides.map(|side| px(Some(side))))
    }

    /// Inner space with the border, which CSS counts into the box (`box-sizing: border-box`).
    pub fn inset(&self) -> Margin {
        // The border takes its room from the inside
        let border = self.border().map_or(0.0, |line| line.width);
        let [top, right, bottom, left] = self.find(Rule::padding).unwrap_or_default();
        // A variant often changes one side only
        let top = self.find(Rule::padding_top).unwrap_or(top);
        let bottom = self.find(Rule::padding_bottom).unwrap_or(bottom);
        let left = self.find(Rule::padding_left).unwrap_or(left);
        let [top, right, bottom, left] = [top, right, bottom, left].map(|side| (side + border) as i8);
        Margin { left, right, top, bottom }
    }

    pub fn font(&self) -> Font {
        let font = self.find(Rule::font).unwrap_or(BODY);
        // The tooltip sets size and line height alone
        let (size, line) = (self.find(Rule::font_size), self.find(Rule::line_height));
        // So do the states of a row with its weight, and hidden sheets with the slant
        let weight = self.find(Rule::font_weight).unwrap_or(font.weight);
        let italic = font.italic || self.has("font-style", "italic");
        Font { size: size.unwrap_or(font.size), line: line.unwrap_or(font.line), weight, italic, ..font }
    }

    /// Whether a rule makes this declaration without a number.
    fn has(&self, property: &str, value: &str) -> bool {
        let same = |decl: &Decl| matches!(decl, Decl::Keyword(p, v) if *p == property && *v == value);
        self.0.iter().any(|rule| rule.decls.iter().any(same))
    }

    /// Extra space between two letters.
    pub fn letter_spacing(&self) -> f32 {
        self.find(Rule::letter_spacing_em).unwrap_or_default() * self.font().size
    }

    pub fn border(&self) -> Option<Line> {
        // A variant often sets only the colour of the border
        let line = self.find(Rule::border).flatten()?;
        Some(Line { paint: self.find(Rule::border_color).unwrap_or(line.paint), ..line })
    }

    /// The lines at the top and at the bottom edge of a strip.
    pub fn edges(&self) -> [Option<Line>; 2] {
        [self.find(Rule::border_top), self.find(Rule::border_bottom)]
    }

    /// The height of both, which is not a part of the padding.
    pub fn edges_height(&self) -> f32 {
        self.edges().into_iter().flatten().map(|line| line.width).sum()
    }

    /// The colour of the moving part of a spinner.
    pub fn top_color(&self, look: Look) -> Color32 {
        color(self.find(Rule::border_top_color), look)
    }

    /// The line around the box, and how far it is from it.
    pub fn outline(&self) -> Option<(Line, f32)> {
        Some((self.find(Rule::outline)?, self.find(Rule::outline_offset).unwrap_or_default()))
    }

    pub fn shadow(&self) -> &'static [ShadowLayer] {
        self.find(Rule::shadow).unwrap_or_default()
    }

    /// The corner for a box of `height`; a pill is as round as the box allows.
    pub fn radius(&self, height: f32) -> CornerRadius {
        let [nw, ne, se, sw] = self.find(Rule::radius).unwrap_or_default().map(|corner| corner.min(height / 2.0) as u8);
        CornerRadius { nw, ne, sw, se }
    }

    pub fn opacity(&self) -> f32 {
        self.find(Rule::opacity).unwrap_or(OPAQUE)
    }

    /// The background, darkened by a `brightness` filter.
    pub fn fill(&self, look: Look) -> Color32 {
        let fill = color(self.find(Rule::background), look);
        // Only the hovered primary button has the filter
        let Some(brightness) = self.find(Rule::brightness) else { return fill };
        let [r, g, b, a] = fill.to_array();
        let scale = |channel: u8| (f32::from(channel) * brightness).round() as u8;
        Color32::from_rgba_premultiplied(scale(r), scale(g), scale(b), a)
    }

    /// The text colour, body text without a rule for it.
    pub fn ink(&self, look: Look) -> Color32 {
        self.find(Rule::color)
            .map_or(crate::theme::ColorToken::Text.color32(look.theme), |paint| color(Some(paint), look))
    }

    /// The colour of a toast level, and the text on it.
    pub fn tone(&self, look: Look) -> (Color32, Color32) {
        (color(self.find(Rule::tone), look), color(self.find(Rule::tone_ink), look))
    }
}

/// CSS px of a length; `auto` and percentages are the layout's business and count as none.
pub(crate) fn px(length: Option<Len>) -> f32 {
    // `calc(100% + 6px)` places something 6 px after its parent, and `min(380px, …)` is capped by the caller
    match length {
        Some(Len::Px(px) | Len::Offset { px, .. } | Len::Min { px, .. }) => px,
        _ => 0.0,
    }
}

/// A length in a parent of `parent` px; without one there is no limit but the parent.
fn px_in(length: Option<Len>, parent: f32) -> f32 {
    // The forms of CSS that the design uses
    match length {
        Some(Len::Px(px)) => px,
        Some(Len::Percent(percent)) => parent * percent / PERCENT,
        Some(Len::Offset { percent, px }) => parent * percent / PERCENT + px,
        // Whichever is smaller
        Some(Len::Min { px, percent }) => px.min(parent * percent / PERCENT),
        Some(Len::Auto) | None => parent,
    }
}

/// The colour of a paint; a gradient or a toast tone has none and is drawn by its widget.
pub(crate) fn color(paint: Option<Paint>, look: Look) -> Color32 {
    paint.and_then(|paint| paint.rgba(look.theme)).map_or(Color32::TRANSPARENT, |rgba| rgba.color32())
}

/// The `egui` font of a CSS font. The two weights of the design are two families.
pub(crate) fn font_id(font: Font) -> FontId {
    // Mono text has one weight
    let family = match (font.mono, font.weight >= UI_LABEL.weight) {
        (true, _) => FontFamily::Monospace,
        (false, true) => medium(),
        (false, false) => FontFamily::Proportional,
    };
    FontId::new(font.size, family)
}
