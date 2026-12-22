//! Readers of the text formats (`$SRC` `formats/*`).

pub mod decode_text;
pub mod doc;
mod doc_pictures;
#[cfg(test)]
mod doc_tests;
pub mod html;
mod inline_builder;
pub mod markdown;
pub mod odf_units;
pub mod odt;
pub mod rtf;
pub mod text;
