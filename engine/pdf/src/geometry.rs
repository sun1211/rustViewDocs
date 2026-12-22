//! Matrices and paths for the PDF interpreter.
// Ported: $SRC packages/engine-ts/src/pdf/geometry.ts

/// A PDF transformation matrix [a, b, c, d, e, f].
pub type Matrix = [f64; 6];

/// The identity matrix.
pub const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
