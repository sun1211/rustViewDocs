//! Vector open path: read the file into the model and build the handle.
// Ported: $SRC packages/engine-ts/src/vector/open.ts
// Engine: $VECTORCRAFT format::load_file

use std::sync::{Arc, Mutex};

use vd_contracts::{EngineError, OpenLimits, VectorHandle};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::PictureCache;

/// What a document shares with its engine.
#[derive(Clone)]
pub struct VectorDeps {
    pub fonts: Arc<FontDb>,
    /// The budget for decoded pictures and their reductions.
    pub pictures: Arc<Mutex<PictureCache>>,
}

/// Opens `VectorCraft` bytes.
///
/// # Errors
/// A damaged document, a newer file version or a limit.
pub fn open_vector(bytes: &[u8], limits: &OpenLimits, deps: VectorDeps) -> Result<Box<dyn VectorHandle>, EngineError> {
    todo!("interface only")
}
