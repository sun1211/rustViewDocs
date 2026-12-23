//! What one artboard may cost to lower and to draw. `$SRC` caps the ops only; a hostile file can also multiply geometry and visits
//! through repeats, blends, envelopes and symbols.
// Why: every number here bounds memory or time before it is spent; legitimate art stays far below

use std::collections::HashMap;
use std::sync::Arc;

use vd_contracts::CancelToken;
use vd_engine_pdf::display::{DisplayOp, OpKind, Paint, TilingPattern};

/// Most anchors, path verbs, mesh triangles and interpolated stops one artboard may produce.
pub const MAX_GEOMETRY: u64 = 8_000_000;
/// Most objects one artboard may visit (symbols and repeats revisit them).
pub const MAX_VISITS: u64 = 2_000_000;
/// Most anchor comparisons blend matching may make.
pub const MAX_BLEND_WORK: u64 = 200_000_000;

/// Most times the rasteriser may draw a pattern cell for one artboard, and most ops it may draw inside those cells.
/// A cell is kept per layer only, so patterns under translucent objects inside patterns multiply level by level.
pub const MAX_CELL_RENDERS: u64 = 4_000;
pub const MAX_CELL_OPS: u64 = 2_000_000;
/// Cells the rasteriser keeps for one layer; with more patterns in a layer every use may render again.
const KEPT_CELLS: usize = 8;

/// What is left. A cancelled budget gives nothing, so every loop that asks stops.
#[derive(Clone, Debug)]
pub struct Budget {
    pub geometry: u64,
    pub visits: u64,
    pub blend_work: u64,
    pub cancel: Option<CancelToken>,
}

impl Default for Budget {
    fn default() -> Self {
        Self { geometry: MAX_GEOMETRY, visits: MAX_VISITS, blend_work: MAX_BLEND_WORK, cancel: None }
    }
}

/// Takes `n` from `left`; false (and nothing left) when there is not enough.
fn take(left: &mut u64, n: u64) -> bool {
    let enough = *left >= n;
    *left = if enough { left.saturating_sub(n) } else { 0 };
    enough
}

impl Budget {
    fn cancelled(&self) -> bool {
        self.cancel.as_ref().is_some_and(CancelToken::is_cancelled)
    }

    pub fn geometry(&mut self, n: u64) -> bool {
        !self.cancelled() && take(&mut self.geometry, n)
    }

    pub fn visit(&mut self, n: u64) -> bool {
        !self.cancelled() && take(&mut self.visits, n)
    }

    pub fn blend_work(&mut self, n: u64) -> bool {
        !self.cancelled() && take(&mut self.blend_work, n)
    }
}

/// Cell renders and the ops drawn in them.
#[derive(Clone, Copy, Default)]
struct CellWork {
    renders: u64,
    ops: u64,
}

impl CellWork {
    fn add(&mut self, other: Self) {
        // A hostile file can pass 2^64
        self.renders = self.renders.saturating_add(other.renders);
        self.ops = self.ops.saturating_add(other.ops);
    }

    fn fits(self) -> bool {
        self.renders <= MAX_CELL_RENDERS && self.ops <= MAX_CELL_OPS
    }
}

/// The patterns one layer paints with, and the work of the layers under it.
#[derive(Default)]
struct Layer<'a> {
    used: Vec<&'a Arc<TilingPattern>>,
    below: CellWork,
}

/// Counts cell work as the rasteriser does it; each pattern's own cost is worked out once.
#[derive(Default)]
struct Cells {
    known: HashMap<usize, CellWork>,
}

impl Cells {
    /// The work of drawing `ops` on a layer of their own.
    fn layer(&mut self, ops: &[DisplayOp]) -> CellWork {
        // First what this layer paints with, and what its groups and masks cost
        let mut layer = Layer::default();
        self.visit(ops, &mut layer);
        let mut distinct: Vec<usize> = layer.used.iter().map(|p| Arc::as_ptr(p) as usize).collect();
        distinct.sort_unstable();
        distinct.dedup();
        // Few patterns are each rendered once; many push each other out, so every use counts
        let kept = distinct.len() <= KEPT_CELLS;
        let mut total = layer.below;
        // Each use in paint order; a kept cell is taken off the list once counted
        for p in layer.used {
            let key = Arc::as_ptr(p) as usize;
            if kept {
                match distinct.binary_search(&key) {
                    Ok(at) => drop(distinct.remove(at)),
                    Err(_) => continue,
                }
            }
            total.add(self.cell(p));
        }
        total
    }

    fn visit<'a>(&mut self, ops: &'a [DisplayOp], layer: &mut Layer<'a>) {
        for op in ops {
            // A soft mask is drawn on a layer of its own
            if let Some(mask) = &op.mask {
                let work = self.layer(&mask.ops);
                layer.below.add(work);
            }
            match &op.kind {
                OpKind::Fill { paint: Paint::Tiling { pattern, .. }, .. }
                | OpKind::Stroke { paint: Paint::Tiling { pattern, .. }, .. } => layer.used.push(pattern),
                // So is a group
                OpKind::Group { ops, .. } => {
                    let work = self.layer(ops);
                    layer.below.add(work);
                }
                _ => {}
            }
        }
    }

    /// One render of a pattern's cell, with what it renders in turn.
    fn cell(&mut self, p: &Arc<TilingPattern>) -> CellWork {
        let key = Arc::as_ptr(p) as usize;
        // Worked out once, however many layers use the pattern
        if let Some(work) = self.known.get(&key) {
            return *work;
        }
        // Lowering bounds how deep patterns hold patterns
        let mut work = self.layer(&p.ops);
        work.add(CellWork { renders: 1, ops: p.ops.len() as u64 });
        self.known.insert(key, work);
        work
    }
}

/// Whether drawing `ops` stays within the cell limits.
pub fn cells_within_budget(ops: &[DisplayOp]) -> bool {
    Cells::default().layer(ops).fits()
}

/// Takes every pattern paint out of `ops`, for an artboard over the cell limits.
pub(crate) fn drop_tiled(ops: &mut Vec<DisplayOp>) {
    // Fills and strokes are the only ops that paint with a pattern
    ops.retain(|op| {
        !matches!(
            op.kind,
            OpKind::Fill { paint: Paint::Tiling { .. }, .. } | OpKind::Stroke { paint: Paint::Tiling { .. }, .. }
        )
    });
    // Groups and masks hold ops of their own
    for op in ops {
        if let Some(mask) = op.mask.as_mut().and_then(Arc::get_mut) {
            drop_tiled(&mut mask.ops);
        }
        if let OpKind::Group { ops, .. } = &mut op.kind {
            drop_tiled(ops);
        }
    }
}
