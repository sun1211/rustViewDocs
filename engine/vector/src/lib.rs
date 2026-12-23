//! L1: document engine, vector.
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

pub mod budget;
pub mod color;
mod context;
pub mod effects;
pub mod gradient;
mod handle;
pub mod json;
pub mod live;
mod lower;
pub mod mesh;
pub mod model;
mod open;
pub mod paths;
pub mod read;
mod text;

pub use open::{VectorDeps, open_vector};
pub use read::read_vector_file;

/// `String.prototype.trim`.
pub(crate) fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'))
}
