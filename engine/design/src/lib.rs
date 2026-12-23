//! L1: document engine, design.
// Documents are hostile input (ARCHITECTURE §12): no unsafe, and nothing that can panic on a bad value
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )
)]

pub mod context;
pub mod figma;
mod handle;
mod lower;
pub mod model;
mod open;
mod paint;
mod read;
mod shapes;
pub mod text;

pub use handle::create_design_handle;
pub use lower::MAX_OPS;
pub use open::{DesignDeps, open_design};
