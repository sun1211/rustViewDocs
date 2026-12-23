//! What lowering shares between its parts: the environment of one screen, the walk's state, page boxes and the
//! conversion of a paint to the display list's paint.
// Ported: $SRC packages/engine-ts/src/design/context.ts

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexSet;
use vd_contracts::{CancelToken, TextRun};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::js;
use vd_engine_pdf::display::{BlendMode, Clip, DisplayOp, ImageRef, OpKind, Paint, Rgb, SoftMask};
use vd_engine_pdf::geometry::{Matrix, apply_matrix};
use vd_engine_vector::budget::{Budget, MAX_VISITS};

use crate::model::{DColor, DDocument, DPaint};
use crate::paint::{Ramp, gradient_shading};
use crate::shapes::{high, low};

/// Most path verbs (and characters and network entries) one screen may produce or walk.
// Why: ops are capped, but each may carry a large outline; 16 million verbs is far above a screen of ordinary shapes
pub const MAX_GEOMETRY: u64 = 16_000_000;
/// Gradient tables kept for one screen; further gradients are sampled as they are painted.
const MAX_TABLES: usize = 512;

/// A box [x0, y0, x1, y1].
pub(crate) type Box4 = [f64; 4];

/// What lowering shares across one screen.
pub(crate) struct Env<'a> {
    pub doc: &'a DDocument,
    pub fonts: &'a FontDb,
    /// Approximations and skipped features, in the order first met.
    pub notes: &'a mut IndexSet<String>,
    /// Ops produced so far.
    pub ops: usize,
    pub images: HashMap<String, Option<ImageRef>>,
    /// The bytes of each image an op refers to by number.
    pub blobs: Vec<Arc<[u8]>>,
    /// Text lines collected while lowering (for search and copy).
    pub runs: Vec<TextRun>,
    pub budget: Budget,
    /// Ramps by the address of their paint, which the document keeps alive.
    pub ramps: HashMap<usize, Arc<Ramp>>,
    /// The drawn box of a node at a depth, so that shared subtrees are measured once.
    pub boxes: HashMap<(u64, u32), Option<Box4>>,
    /// The nodes on the way down to the one being drawn.
    pub path: Vec<u64>,
    /// An image member could not be read: the screen is shown blank.
    pub failed: bool,
}

impl<'a> Env<'a> {
    pub fn new(
        doc: &'a DDocument,
        fonts: &'a FontDb,
        notes: &'a mut IndexSet<String>,
        cancel: Option<&CancelToken>,
        // Everything else starts empty
    ) -> Self {
        // A cancelled budget gives nothing, so every loop that asks stops
        let budget =
            Budget { geometry: MAX_GEOMETRY, visits: MAX_VISITS, cancel: cancel.cloned(), ..Budget::default() };
        // The rest is collected while the screen is walked
        Self {
            doc,
            fonts,
            // What the caller lends for this screen
            notes,
            budget,
            ops: 0,
            images: HashMap::new(),
            blobs: Vec::new(),
            runs: Vec::new(),
            ramps: HashMap::new(),
            boxes: HashMap::new(),
            path: Vec::new(),
            failed: false,
        }
    }

    pub fn note(&mut self, what: &str) {
        if !self.notes.contains(what) {
            self.notes.insert(what.to_owned());
        }
    }

    /// Pays for visiting `n` nodes; false (noted) when the screen cannot.
    pub fn visit(&mut self, n: usize) -> bool {
        // Once refused, the budget gives nothing more
        let paid = self.budget.visit(n as u64);
        if !paid {
            self.note("ops-capped");
        }
        paid
    }

    /// Pays for `n` verbs, characters or network entries; false (noted) when the screen cannot.
    pub fn geometry(&mut self, n: usize) -> bool {
        // A screen over the budget is drawn partly and says so
        let paid = self.budget.geometry(n as u64);
        if !paid {
            self.note("ops-capped");
        }
        paid
    }
}

/// The walk's state: the node-to-page matrix and the clip in force.
#[derive(Clone)]
pub(crate) struct State {
    pub m: Matrix,
    pub clip: Option<Arc<Clip>>,
}

/// An op under the clip in force.
pub(crate) fn op(s: &State, alpha: f64, blend: BlendMode, mask: Option<Arc<SoftMask>>, kind: OpKind) -> DisplayOp {
    DisplayOp { clip: s.clip.clone(), alpha, blend, mask, kind }
}

/// A box in node space as a page-space box under `m`.
pub(crate) fn page_box([x0, y0, x1, y1]: Box4, m: &Matrix) -> Box4 {
    let points = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| apply_matrix(m, x, y));
    // A NaN stays NaN, as with `Math.min`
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

/// Display colour 0..1 to bytes.
pub(crate) fn bytes(c: DColor) -> Rgb {
    [c.r, c.g, c.b].map(|v| js::round(v * 255.0).clamp(0.0, 255.0) as u8)
}

/// The paint of a fill or stroke on a `w` × `h` node under `m`, with the alpha the op carries; images are made elsewhere.
pub(crate) fn paint_of(env: &mut Env, p: &DPaint, size: (f64, f64), m: &Matrix) -> Option<(Paint, f64)> {
    match p {
        // Solid colours fold their alpha and opacity into the op's alpha
        DPaint::Solid { color, opacity, .. } => {
            let alpha = color.a * opacity;
            (alpha > 0.0).then(|| (Paint::Rgb(bytes(*color)), alpha))
        }
        // Gradients carry theirs in the shader (node space to page by the node's matrix)
        DPaint::Gradient { kind, stops, from, to, width, opacity, .. } => {
            if stops.is_empty() || *opacity <= 0.0 {
                return None;
            }
            let key = std::ptr::from_ref(p) as usize;
            // One ramp per paint: the node size and matrix differ, the colours do not
            let ramp = match env.ramps.get(&key) {
                Some(ramp) => ramp.clone(),
                None => {
                    let ramp = Arc::new(Ramp::new(stops, *opacity, env.ramps.len() < MAX_TABLES));
                    env.ramps.insert(key, ramp.clone());
                    ramp
                }
            };
            let shading = gradient_shading(ramp, *kind, [*from, *to, *width], size);
            Some((Paint::Shader { shading: Arc::new(shading), matrix: *m }, 1.0))
        }
        DPaint::Image { .. } => None,
    }
}

/// The blend mode of a paint.
pub(crate) fn blend_of(p: &DPaint) -> BlendMode {
    match p {
        DPaint::Solid { blend, .. } | DPaint::Gradient { blend, .. } | DPaint::Image { blend, .. } => *blend,
    }
}
