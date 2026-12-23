//! Live effects of an appearance as display-list group filters: Gaussian blur, drop shadow, outer and inner glow,
//! feather. Every other effect is skipped and reported. Distances are document units, scaled to page units.
// Ported: $SRC packages/engine-ts/src/vector/effects.ts
// Engine: $VECTORCRAFT effects::raster::raster_effects, catalog.rs (defaults), render::fx

use vd_engine_base::js;
use vd_engine_pdf::display::{BlendMode, GroupFilter, Rgb};

use crate::color::parse_hex;
use crate::json::Json;
use crate::model::{VEffect, num};
use crate::paths::high;

/// A blend mode parameter: letters only, any case ("Color Dodge" is colordodge).
fn mode(v: Option<&Json>, fallback: BlendMode) -> BlendMode {
    // Only the letters count
    let name: String =
        v.and_then(Json::as_str).unwrap_or_default().to_lowercase().chars().filter(char::is_ascii_lowercase).collect();
    // An unknown name keeps the effect's own default
    // Spaces and capitals were dropped above
    match name.as_str() {
        "normal" => BlendMode::Normal,
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "overlay" => BlendMode::Overlay,
        "darken" => BlendMode::Darken,
        "lighten" => BlendMode::Lighten,
        "colordodge" => BlendMode::ColorDodge,
        "colorburn" => BlendMode::ColorBurn,
        "hardlight" => BlendMode::HardLight,
        "softlight" => BlendMode::SoftLight,
        "difference" => BlendMode::Difference,
        "exclusion" => BlendMode::Exclusion,
        _ => fallback,
    }
}

/// A `#rrggbb` colour parameter as bytes.
fn color(v: Option<&Json>, fallback: Rgb) -> Rgb {
    let parsed = v.and_then(Json::as_str).and_then(parse_hex);
    parsed.map_or(fallback, |c| c.map(|x| js::round(x * 255.0) as u8))
}

/// A parameter clamped to a range.
fn param(p: &Json, key: &str, d: f64, lo: f64, hi: f64) -> f64 {
    num(p.get(key), d).clamp(lo, hi)
}

/// The result of translating an effect list.
#[derive(Debug, Default)]
pub struct EffectFilters {
    /// Filters in stack order, distances in page units.
    pub filters: Vec<GroupFilter>,
    /// Ids of visible effects that are not drawn.
    pub skipped: Vec<String>,
    /// How far (page units) the filters paint beyond the content.
    pub reach: f64,
}

/// A drop shadow or outer glow: an offset copy of the alpha, blurred, under the content.
fn shadow(p: &Json, dx: f64, dy: f64, sigma: f64, fallback: Rgb, blend: BlendMode) -> GroupFilter {
    // No spread and no knockout: the reference has neither
    GroupFilter::Shadow {
        dx,
        dy,
        sigma,
        color: color(p.get("color"), fallback),
        // Written in percent
        opacity: param(p, "opacity", 75.0, 0.0, 100.0) / 100.0,
        blend: mode(p.get("mode"), blend),
        spread: 0.0,
        knockout: false,
    }
}

/// Translates effects into group filters. `scale` converts document units to page units.
#[must_use]
pub fn effect_filters(effects: &[VEffect], scale: f64) -> EffectFilters {
    let mut out = EffectFilters::default();
    // Hidden effects neither draw nor warn
    for e in effects.iter().filter(|e| e.visible) {
        let p = &*e.params;
        // Sigma is half the blur size
        let sigma = |key: &str| (param(p, key, 5.0, 0.0, 1000.0) / 2.0) * scale;
        // Three sigma on each side holds the visible part of a blur
        match &*e.id {
            "blur.gaussian" => {
                let sigma = sigma("radius");
                out.filters.push(GroupFilter::Blur { sigma });
                out.reach = high(out.reach, 3.0 * sigma);
            }
            "stylize.dropShadow" => {
                let sigma = sigma("blur");
                let dx = param(p, "x", 7.0, -1e4, 1e4) * scale;
                let dy = param(p, "y", 7.0, -1e4, 1e4) * scale;
                out.filters.push(shadow(p, dx, dy, sigma, [0, 0, 0], BlendMode::Multiply));
                out.reach = high(out.reach, 3.0 * sigma + high(dx.abs(), dy.abs()));
            }
            "stylize.outerGlow" => {
                // No offset; yellow and Screen by default
                let sigma = sigma("blur");
                out.filters.push(shadow(p, 0.0, 0.0, sigma, [255, 255, 0], BlendMode::Screen));
                out.reach = high(out.reach, 3.0 * sigma);
            }
            // Inside the shape, so it adds no reach
            "stylize.innerGlow" => {
                let source = p.get("source").and_then(Json::as_str).unwrap_or("edge");
                out.filters.push(GroupFilter::InnerGlow {
                    sigma: sigma("blur"),
                    color: color(p.get("color"), [255, 255, 255]),
                    opacity: param(p, "opacity", 75.0, 0.0, 100.0) / 100.0,
                    blend: mode(p.get("mode"), BlendMode::Screen),
                    center: source.to_lowercase() == "center",
                });
            }
            "stylize.feather" => out.filters.push(GroupFilter::Feather { sigma: sigma("radius") }),
            id => out.skipped.push(id.to_owned()),
        }
    }
    out
}
