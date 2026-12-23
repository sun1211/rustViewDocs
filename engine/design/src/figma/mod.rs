//! Figma `.fig` files: the container, the kiwi decoder and the scene that makes design nodes when asked.
// Documents are hostile input (ARCHITECTURE §12): every count, size and walk here is bounded
// Ported: $SRC packages/engine-ts/src/design/figma/
// Engine: $FIGCRAFT format (fig)

mod container;
mod geometry;
pub mod kiwi;
mod paints;
mod read;
mod scene;
mod text;
mod values;

pub(crate) use container::{FIG_MAGIC, Source};
pub(crate) use read::read_fig_document;
