//! The Word kind: model, layout, handle (`$SRC` `word/*`).

// Layout geometry is floating point over values the readers bound
#![allow(clippy::arithmetic_side_effects, clippy::neg_cmp_op_on_partial_ord)]

pub mod docx;
pub mod handle;
pub mod hyphenate;
pub mod layout;
pub mod model;
pub mod numfmt;
pub mod symbol_fonts;

use std::sync::Arc;

use vd_contracts::WordHandle;

use self::handle::{WordDeps, create_word_handle};
use self::model::WordModel;

/// The handle of a model; fonts embedded in the document are visible to it only.
#[must_use]
pub fn open_model(model: WordModel, mut deps: WordDeps) -> Box<dyn WordHandle> {
    // A private font set when the document brings its own
    if !model.embedded_fonts.is_empty() {
        deps.fonts = Arc::clone(&deps.fonts).with_document_fonts(&model.embedded_fonts);
    }
    create_word_handle(model, deps)
}
