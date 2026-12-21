//! Colours and sizes read from the design file's `tokens-json`, so the spike has no colour literal of its own.

use eframe::egui::Color32;

const DESIGN: &str = include_str!("../../../docs/design/viewdocs-design-system.html");

/// The tokens of one theme.
pub struct Theme {
    json: serde_json::Value,
    dark: bool,
}

impl Theme {
    pub fn new(dark: bool) -> Result<Self, String> {
        // The JSON sits in one <script id="tokens-json"> element
        let start = DESIGN.find(r#"<script id="tokens-json""#).ok_or("no tokens")?;
        let body = &DESIGN[start..];
        let body = &body[body.find('>').ok_or("no tokens")? + 1..];
        let body = &body[..body.find("</script>").ok_or("no tokens")?];
        Ok(Self { json: serde_json::from_str(body).map_err(|e| e.to_string())?, dark })
    }

    /// A colour token by name; magenta marks a name the design does not have.
    pub fn color(&self, name: &str) -> Color32 {
        let theme = if self.dark { "dark" } else { "light" };
        self.json["color"]["tokens"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|t| t["name"] == name)
            .and_then(|t| t["value"][theme].as_str())
            .and_then(hex)
            .unwrap_or(Color32::from_rgb(255, 0, 255))
    }

    /// A pixel token (`space-*`, `radius-*`, size) by name; 0 when unknown.
    pub fn px(&self, name: &str) -> f32 {
        ["spacing", "radius", "size"]
            .iter()
            .flat_map(|g| self.json[g]["tokens"].as_array().into_iter().flatten())
            .find(|t| t["name"] == name)
            .and_then(|t| t["value"].as_str())
            .and_then(|v| v.trim_end_matches("px").parse().ok())
            .unwrap_or(0.0)
    }
}

/// "#RRGGBB" or "#RRGGBBAA".
fn hex(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#')?;
    let v = |i: usize| h.get(i..i + 2).and_then(|p| u8::from_str_radix(p, 16).ok());
    let a = if h.len() == 8 { v(6)? } else { 255 };
    Some(Color32::from_rgba_unmultiplied(v(0)?, v(2)?, v(4)?, a))
}
