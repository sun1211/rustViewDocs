//! Fonts: the TrueType reader, the registry with Office-font substitution and measurement, embedded fonts and
//! bidirectional text (`$SRC` `fonts/*`). Fonts come from the bundled pack, the system or a document, never from a
//! network, and every font file is untrusted input.

pub mod bidi;
pub mod db;
pub mod embedded;
mod tables;
pub mod truetype;
