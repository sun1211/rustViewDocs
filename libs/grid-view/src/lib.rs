//! L1: grid-view library (`$SRC` `features/{grid-view,draw}`): sheet viewport maths, cell text rules, selection,
//! copy, statistics and chart primitives. Pure.

pub mod copy;
pub mod draw;
pub mod formula_text;
pub mod metrics;
pub mod selection;
pub mod stats;
pub mod text_layout;
pub mod units;
pub mod window;

/// A1 references, column labels and grid limits (`$SRC` `grid-view/labels.ts`); they live in `vd-doc-rules`.
pub use vd_doc_rules::a1 as labels;
