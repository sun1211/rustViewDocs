//! Colour conversion for vector art: CMYK, Gray as ink and Lab to display sRGB, and the `OKLab` mix.
// Ported: $SRC packages/engine-ts/src/vector/color.ts

/// Display colour, components 0..1.
pub type Rgb01 = [f64; 3];
