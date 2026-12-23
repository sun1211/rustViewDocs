//! Figma `.fig` files: the container, the kiwi decoder and the scene that makes design nodes when asked.
// Documents are hostile input (ARCHITECTURE §12): every count, size and walk here is bounded
// Ported: $SRC packages/engine-ts/src/design/figma/
// Engine: $FIGCRAFT format (fig)

pub mod kiwi;
