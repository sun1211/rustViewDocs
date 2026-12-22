//! Where an in-document find starts (`$SRC` `features/search/anchor.ts`).

use vd_contracts::{ChunkLocation, FindHit};

/// True when `hit` is at or after `anchor` in reading order.
#[must_use]
pub fn is_at_or_after(hit: &FindHit, anchor: &ChunkLocation) -> bool {
    todo!()
}
