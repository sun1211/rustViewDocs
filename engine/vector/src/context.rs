//! What lowering shares between its parts: the environment of one artboard, page boxes and the conversion of a paint to
//! the display list's paint. Split from `lower.rs` so that text drawing can use it without a cycle.
// Ported: $SRC packages/engine-ts/src/vector/context.ts

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexSet;
use vd_contracts::CancelToken;
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::js;
use vd_engine_pdf::display::{BlendMode, Clip, DisplayOp, ImageRef, OpKind, Paint, Rgb, SoftMask};
use vd_engine_pdf::geometry::{Matrix, apply_matrix};

use crate::budget::Budget;
use crate::color::Rgb01;
use crate::gradient::{Ramp, fit_geom, gradient_shading, ramp_of};
use crate::model::{BoxPt, VDocument, VPaint, VStop};
use crate::paths::{high, low};
use crate::text::TextObj;

/// Gradient tables kept for one artboard; further gradients are sampled as they are painted.
const MAX_TABLES: usize = 512;

/// A ramp and the stops its key is the address of.
type KeptRamp = (Arc<[VStop]>, Ramp);

/// What lowering shares across one artboard: the document, the notes, budgets and caches.
pub(crate) struct Env<'a> {
    pub doc: &'a VDocument,
    /// Approximations and skipped features, in the order first met.
    pub notes: &'a mut IndexSet<String>,
    pub fonts: &'a FontDb,
    pub cancel: Option<&'a CancelToken>,
    /// Ops produced so far.
    pub ops: usize,
    /// Repeat instances drawn so far.
    pub repeats: usize,
    /// Symbol nesting.
    pub symbol_depth: u32,
    pub budget: Budget,
    /// Text records already read, by the address of the record, which the document keeps alive.
    pub texts: HashMap<usize, Arc<TextObj>>,
    pub images: HashMap<Arc<str>, Option<ImageRef>>,
    /// The bytes of each image an op refers to by number.
    pub blobs: Vec<Arc<[u8]>>,
    /// Tiling paints already made, by pattern name and placement, so the rasteriser renders each cell once.
    pub patterns: HashMap<String, Option<Paint>>,
    /// Ramps by the address of their stops, which the kept source keeps alive.
    pub ramps: HashMap<(usize, bool), KeptRamp>,
    /// Artboard size in points, for culling.
    pub width: f64,
    pub height: f64,
}

impl Env<'_> {
    /// Charges the copying or hashing of a name; false (noted) when the artboard cannot pay it.
    pub fn affords_name(&mut self, name: &str) -> bool {
        // One visit for each 64 bytes
        let paid = self.budget.visit(name.len() as u64 / 64);
        if !paid {
            self.note("ops-capped");
        }
        paid
    }

    pub fn note(&mut self, what: &str) {
        if !self.notes.contains(what) {
            self.notes.insert(what.to_owned());
        }
    }
}

/// The walk's state: the document-to-page matrix and the clip in force.
#[derive(Clone)]
pub(crate) struct State {
    pub m: Matrix,
    pub clip: Option<Arc<Clip>>,
}

/// Display colour 0..1 to bytes.
pub(crate) fn bytes(c: Rgb01) -> Rgb {
    c.map(|v| js::round(v * 255.0).clamp(0.0, 255.0) as u8)
}

/// An op under the clip in force.
pub(crate) fn op(s: &State, alpha: f64, blend: BlendMode, mask: Option<Arc<SoftMask>>, kind: OpKind) -> DisplayOp {
    DisplayOp { clip: s.clip.clone(), alpha, blend, mask, kind }
}

/// The box around four points.
pub(crate) fn box_of(points: [(f64, f64); 4]) -> BoxPt {
    // One extreme of one axis; a NaN stays NaN, as with `Math.min`
    let fold = |f: fn(f64, f64) -> f64, start: f64, x: bool| {
        points.iter().fold(start, |acc, p| f(acc, if x { p.0 } else { p.1 }))
    };
    // Left, top, right, bottom
    [
        fold(low, f64::INFINITY, true),
        fold(low, f64::INFINITY, false),
        fold(high, f64::NEG_INFINITY, true),
        fold(high, f64::NEG_INFINITY, false),
    ]
}

/// A document-space box as a page-space box under `m`.
pub(crate) fn page_box([x0, y0, x1, y1]: BoxPt, m: &Matrix) -> BoxPt {
    box_of([(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| apply_matrix(m, x, y)))
}

/// The paint of a fill or stroke over an object whose document-space box is `object`; `None` when nothing is painted.
pub(crate) fn paint_of(env: &mut Env, p: &VPaint, object: Option<BoxPt>, s: &State) -> Option<Paint> {
    match p {
        // Nothing and a flat colour need no box
        VPaint::None => None,
        VPaint::Solid(rgb) => Some(Paint::Rgb(bytes(*rgb))),
        VPaint::Gradient { gradient: g, geom, angle } => {
            // An unplaced gradient is fitted to the object's box; the shading is in document space
            if g.stops.is_empty() {
                return None;
            }
            let geom = geom.unwrap_or_else(|| fit_geom(g.kind, object.unwrap_or([0.0, 0.0, 1.0, 1.0]), *angle));
            // One ramp per list of stops and mixing method
            let key = (Arc::as_ptr(&g.stops).cast::<u8>() as usize, g.perceptual);
            let ramp = match env.ramps.get(&key) {
                Some((_, ramp)) => ramp.clone(),
                None => {
                    let keep = env.ramps.len() < MAX_TABLES;
                    // Without a kept ramp the stops are sorted again at every use
                    if !keep && !env.budget.geometry(g.stops.len() as u64) {
                        env.note("ops-capped");
                        return None;
                    }
                    let ramp = ramp_of(g, keep);
                    if keep {
                        env.ramps.insert(key, (g.stops.clone(), ramp.clone()));
                    }
                    ramp
                }
            };
            Some(Paint::Shader { shading: Arc::new(gradient_shading(g.kind, ramp, geom)), matrix: s.m })
        }
        // Patterns are tiled by the caller; anywhere else they paint nothing
        VPaint::Pattern { .. } => {
            env.note("pattern-fill");
            None
        }
    }
}
