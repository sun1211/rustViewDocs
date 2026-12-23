//! L1: document engine, pdf.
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

pub mod ccitt;
pub mod crypt;
pub mod display;
pub mod document;
pub mod filters;
pub mod font;
pub mod geometry;
mod handle;
pub mod objects;
mod open;
pub mod page;
pub mod parser;
pub mod text;

pub use open::open_pdf;
