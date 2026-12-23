//! What one artboard may cost to lower. `$SRC` caps the ops only; a hostile file can also multiply geometry and visits
//! through repeats, blends, envelopes and symbols.
// Why: every number here bounds memory or time before it is spent; legitimate art stays far below

/// Most anchors, path verbs, mesh triangles and interpolated stops one artboard may produce.
pub const MAX_GEOMETRY: u64 = 8_000_000;
/// Most objects one artboard may visit (symbols and repeats revisit them).
pub const MAX_VISITS: u64 = 2_000_000;
/// Most anchor comparisons blend matching may make.
pub const MAX_BLEND_WORK: u64 = 200_000_000;

/// What is left.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub geometry: u64,
    pub visits: u64,
    pub blend_work: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Self { geometry: MAX_GEOMETRY, visits: MAX_VISITS, blend_work: MAX_BLEND_WORK }
    }
}

/// Takes `n` from `left`; false (and nothing left) when there is not enough.
fn take(left: &mut u64, n: u64) -> bool {
    let enough = *left >= n;
    *left = if enough { left.saturating_sub(n) } else { 0 };
    enough
}

impl Budget {
    pub fn geometry(&mut self, n: u64) -> bool {
        take(&mut self.geometry, n)
    }

    pub fn visit(&mut self, n: u64) -> bool {
        take(&mut self.visits, n)
    }

    pub fn blend_work(&mut self, n: u64) -> bool {
        take(&mut self.blend_work, n)
    }
}
