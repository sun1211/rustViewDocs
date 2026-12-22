//! Where an in-document find starts (`$SRC` `features/search/anchor.ts`).

use vd_contracts::{ChunkLocation, FindHit};

/// True when `hit` is at or after `anchor` in reading order.
#[must_use]
pub fn is_at_or_after(hit: &FindHit, anchor: &ChunkLocation) -> bool {
    match (hit, *anchor) {
        // A cell anchor gives paged hits no order, so it does not hold the search back
        (FindHit::Paged { .. }, ChunkLocation::Cell { .. }) => true,
        // A paged hit compares by page or slide
        (FindHit::Paged { index, .. }, ChunkLocation::Page { index: from } | ChunkLocation::Slide { index: from }) => {
            *index >= from
        }
        // A cell hit compares sheet first, then row, then column
        (FindHit::Cell { sheet, row, col, .. }, ChunkLocation::Cell { sheet: s, row: r, col: c }) => {
            (*sheet, *row, *col) >= (s, r, c)
        }
        (FindHit::Cell { .. }, _) => true,
    }
}
