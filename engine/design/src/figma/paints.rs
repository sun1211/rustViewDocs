//! Figma paints, strokes, effects and blend modes as the design model's. What the viewer does not draw is noted.
// Ported: $SRC packages/engine-ts/src/design/figma/paints.ts
// Engine: $FIGCRAFT format (fig/map/paint: paint, stroke, effect; gradient handles from the paint transform)

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use indexmap::IndexSet;
use vd_engine_pdf::display::BlendMode;
use vd_engine_pdf::geometry::{IDENTITY, apply_matrix, invert_matrix};

use super::kiwi::Value;
use super::values::{color_of, flag, is_rec, list, matrix_of, num, short_lower, size_of, str_of};
use crate::model::{Align, DEffect, DPaint, DShadow, DStroke, GradientKind, Join};

/// Longest image hash a file names, in bytes.
const MAX_HASH_BYTES: usize = 64;
/// Most images kept from inside messages.
const MAX_EMBEDDED: usize = 4096;

/// Images that travel inside a message, by hash; the document's image reader shares them.
pub(crate) type Embedded = Arc<Mutex<HashMap<String, Arc<[u8]>>>>;

/// What paint mapping needs from the scene.
pub(crate) struct PaintEnv<'a> {
    pub notes: &'a mut IndexSet<String>,
    /// The blobs of the message: a bare canvas carries its images in them.
    pub blobs: &'a [Arc<[u8]>],
    pub embedded: &'a Embedded,
}

impl PaintEnv<'_> {
    pub(crate) fn note(&mut self, what: String) {
        self.notes.insert(what);
    }

    /// The blob at an index from the file.
    fn blob(&self, index: f64) -> Option<&Arc<[u8]>> {
        // Only a whole number of 0 or more names one
        (index >= 0.0 && index.fract() == 0.0).then(|| self.blobs.get(index as usize)).flatten()
    }

    fn embed(&self, hash: &str, bytes: &Arc<[u8]>) {
        let mut kept = self.embedded.lock().unwrap_or_else(PoisonError::into_inner);
        // The first bytes of a hash stay
        if !kept.contains_key(hash) && kept.len() < MAX_EMBEDDED {
            kept.insert(hash.to_owned(), bytes.clone());
        }
    }
}

/// A blend mode; pass-through and absent are Normal, unsupported ones are noted.
pub(crate) fn blend_of(v: Option<&Value>, env: &mut PaintEnv) -> BlendMode {
    match str_of(v, "NORMAL") {
        "NORMAL" | "PASS_THROUGH" | "UNSET" => BlendMode::Normal,
        // The modes the display list has
        "MULTIPLY" => BlendMode::Multiply,
        "SCREEN" => BlendMode::Screen,
        "OVERLAY" => BlendMode::Overlay,
        "DARKEN" => BlendMode::Darken,
        "LIGHTEN" => BlendMode::Lighten,
        "COLOR_DODGE" => BlendMode::ColorDodge,
        "COLOR_BURN" => BlendMode::ColorBurn,
        "HARD_LIGHT" => BlendMode::HardLight,
        "SOFT_LIGHT" => BlendMode::SoftLight,
        "DIFFERENCE" => BlendMode::Difference,
        "EXCLUSION" => BlendMode::Exclusion,
        // The display list has no other mode
        // Reported by its name
        other => {
            env.note(format!("blend-mode:{}", short_lower(other)));
            BlendMode::Normal
        }
    }
}

/// The lowercase hex of an image hash; `None` when it is empty or longer than any a file names.
fn hash_hex(v: Option<&Value>) -> Option<String> {
    let Some(Value::Bytes(bytes)) = v else { return None };
    // No hash, or one longer than any file names
    if bytes.is_empty() || bytes.len() > MAX_HASH_BYTES {
        return None;
    }
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// A gradient paint: stops, and the handles as the paint transform's inverse of three points of gradient space.
fn gradient(p: &Value, kind: &str, opacity: f64, blend: BlendMode) -> DPaint {
    let kind = match kind {
        "GRADIENT_RADIAL" => GradientKind::Radial,
        "GRADIENT_ANGULAR" => GradientKind::Angular,
        "GRADIENT_DIAMOND" => GradientKind::Diamond,
        _ => GradientKind::Linear,
    };
    // A transform that cannot be inverted leaves the gradient space as it is
    let inverse = matrix_of(p.get("transform")).and_then(|m| invert_matrix(&m)).unwrap_or(IDENTITY);
    // A linear one runs along the top edge of gradient space, the others from its centre
    let points = if kind == GradientKind::Linear {
        [(0.0, 0.5), (1.0, 0.5), (0.0, 1.0)]
    } else {
        [(0.5, 0.5), (1.0, 0.5), (0.5, 1.0)]
    };
    let [from, to, width] = points.map(|(x, y)| apply_matrix(&inverse, x, y));
    // At most 512 stops, records only
    let stops = list(p.get("stops")).iter().take(512).filter(|s| is_rec(Some(s)));
    let stops = stops.map(|s| (num(s.get("position"), 0.0), color_of(s.get("color")))).collect();
    DPaint::Gradient { kind, stops, from, to, width, opacity, blend }
}

/// An image paint: the picture is named by its hash; its bytes come from the archive or from the message.
fn image(p: &Value, opacity: f64, blend: BlendMode, env: &mut PaintEnv) -> Option<DPaint> {
    let image = p.get("image");
    // Without a hash there is no picture
    let Some(hash) = hash_hex(image.and_then(|i| i.get("hash"))) else {
        env.note("image-missing".to_owned());
        return None;
    };
    let embedded = env.blob(num(image.and_then(|i| i.get("dataBlob")), -1.0));
    // A pasted file carries the bytes itself
    if let Some(bytes) = embedded.filter(|b| !b.is_empty()) {
        env.embed(&hash, bytes);
    }
    // The file's scale modes
    let mode = match str_of(p.get("imageScaleMode"), "FILL") {
        "FIT" => "fit",
        "TILE" => "tile",
        "STRETCH" => "stretch",
        _ => "fill",
    };
    Some(DPaint::Image { hash, mode: mode.to_owned(), opacity, blend })
}

/// One paint; `None` when it is hidden or of a kind that does not paint.
fn paint_of(p: &Value, env: &mut PaintEnv) -> Option<DPaint> {
    // 1. Hidden paints and common fields
    if !is_rec(Some(p)) || !flag(p.get("visible"), true) {
        return None;
    }
    let opacity = num(p.get("opacity"), 1.0).clamp(0.0, 1.0);
    let blend = blend_of(p.get("blendMode"), env);
    let kind = str_of(p.get("type"), "");
    // 2. Solid, gradients by their prefix, images; the rest is not drawn
    if kind == "SOLID" {
        return Some(DPaint::Solid { color: color_of(p.get("color")), opacity, blend });
    }
    if kind.starts_with("GRADIENT_") {
        return Some(gradient(p, kind, opacity, blend));
    }
    if kind == "IMAGE" {
        return image(p, opacity, blend, env);
    }
    // Videos, emoji and the rest
    let name = if kind.is_empty() { "unknown".to_owned() } else { short_lower(kind) };
    env.note(format!("paint:{name}"));
    None
}

/// A list of paints (the first is the bottom one); at most 64 per node.
pub(crate) fn paints_of(v: Option<&Value>, env: &mut PaintEnv) -> Vec<DPaint> {
    list(v).iter().take(64).filter_map(|p| paint_of(p, env)).collect()
}

/// The stroke settings of a node.
pub(crate) fn stroke_of<'a>(side: impl Fn(&str) -> Option<&'a Value>, has_sides: bool) -> DStroke {
    // Per-side weights are never negative
    let weight = |name| num(side(name), 0.0).max(0.0);
    let sides = has_sides
        .then(|| ["borderTopWeight", "borderRightWeight", "borderBottomWeight", "borderLeftWeight"].map(weight));
    // The file's upper-case names become the model's
    let align = match str_of(side("strokeAlign"), "INSIDE") {
        "CENTER" => Align::Center,
        "OUTSIDE" => Align::Outside,
        _ => Align::Inside,
    };
    // Corners
    let join = match str_of(side("strokeJoin"), "MITER") {
        "ROUND" => Join::Round,
        "BEVEL" => Join::Bevel,
        _ => Join::Miter,
    };
    let cap = short_lower(str_of(side("strokeCap"), "NONE"));
    // Finite lengths of 0 or more
    let dashes = list(side("dashPattern")).iter().filter_map(|d| match d {
        Value::Num(n) if n.is_finite() && *n >= 0.0 => Some(*n),
        _ => None,
    });
    // A missing weight is one point and a miter limit below one is one
    DStroke {
        weight: num(side("strokeWeight"), 1.0).max(0.0),
        align,
        sides,
        cap_start: cap.clone(),
        cap_end: cap,
        join,
        miter: num(side("miterLimit"), 4.0).max(1.0),
        dashes: dashes.take(12).collect(),
    }
}

/// The effects of a node: shadows and blurs are drawn; grain, noise, texture and glass are noted.
pub(crate) fn effects_of(v: Option<&Value>, env: &mut PaintEnv) -> Vec<DEffect> {
    let mut out = Vec::new();
    // At most 32 effects; hidden ones are skipped
    for e in list(v).iter().take(32) {
        if !is_rec(Some(e)) || !flag(e.get("visible"), true) {
            continue;
        }
        let kind = str_of(e.get("type"), "");
        // Shadows and blurs share the radius field
        let radius = num(e.get("radius"), 0.0).max(0.0);
        out.push(match kind {
            "DROP_SHADOW" | "INNER_SHADOW" => {
                let (dx, dy) = size_of(e.get("offset")).unwrap_or((0.0, 0.0));
                // A shadow keeps its own blend mode
                let shadow = DShadow {
                    color: color_of(e.get("color")),
                    dx,
                    dy,
                    radius,
                    spread: num(e.get("spread"), 0.0),
                    blend: blend_of(e.get("blendMode"), env),
                    show_behind: flag(e.get("showShadowBehindNode"), false),
                };
                if kind == "DROP_SHADOW" { DEffect::DropShadow(shadow) } else { DEffect::InnerShadow(shadow) }
            }
            "FOREGROUND_BLUR" | "BACKGROUND_BLUR" => {
                // A progressive blur is drawn as a uniform one, and said so
                if str_of(e.get("blurOpType"), "NORMAL") == "PROGRESSIVE" {
                    env.note("progressive-blur".to_owned());
                }
                if kind == "FOREGROUND_BLUR" {
                    DEffect::LayerBlur { radius }
                } else {
                    DEffect::BackgroundBlur { radius }
                }
            }
            // Grain, noise, texture and glass are reported, not drawn
            other => {
                env.note(format!("effect:{}", short_lower(other)));
                DEffect::Other
            }
        });
    }
    out
}
