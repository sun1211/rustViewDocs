//! L1: document engine, base.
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

pub mod color;
pub mod crypto;
mod deflate;
pub use deflate::unzlib;
pub mod fonts;
pub mod image;
pub mod js;
pub mod package;
pub mod raster;
pub mod scene;
