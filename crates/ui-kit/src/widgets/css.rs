//! The rules that apply to one element, read the way CSS cascades: a later rule wins.

use eframe::egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Vec2, vec2};

use super::Look;
use crate::fonts::medium;
use crate::style::{Font, Len, Line, Paint, Rule};
use crate::theme::{OPAQUE, ShadowLayer, UI_BODY, UI_LABEL};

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
        px(self.find(Rule::margin_top))
    }

    pub fn margin_bottom(&self) -> f32 {
        px(self.find(Rule::margin_bottom))
    }

    pub fn margin_left(&self) -> f32 {
        px(self.find(Rule::margin_left))
    }

    /// Outer space: top, right, bottom, left.
    pub fn margin(&self) -> [f32; 4] {
        self.find(Rule::margin).map_or([0.0; 4], |sides| sides.map(|side| px(Some(side))))
    }

    /// Inner space with the border, which CSS counts into the box (`box-sizing: border-box`).
    pub fn inset(&self) -> Margin {
        let border = self.border().map_or(0.0, |line| line.width);
        let [top, right, bottom, left] = self.find(Rule::padding).unwrap_or_default().map(|side| (side + border) as i8);
        Margin { left, right, top, bottom }
    }

    pub fn font(&self) -> Font {
        let font = self.find(Rule::font).unwrap_or(BODY);
        // The tooltip sets size and line height alone
        let (size, line) = (self.find(Rule::font_size), self.find(Rule::line_height));
        Font { size: size.unwrap_or(font.size), line: line.unwrap_or(font.line), ..font }
    }

    pub fn border(&self) -> Option<Line> {
        // A variant often sets only the colour of the border
        let line = self.find(Rule::border).flatten()?;
        Some(Line { paint: self.find(Rule::border_color).unwrap_or(line.paint), ..line })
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
        // Every rule of the app rounds all four corners alike
        let [corner, ..] = self.find(Rule::radius).unwrap_or_default();
        CornerRadius::same(corner.min(height / 2.0) as u8)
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
