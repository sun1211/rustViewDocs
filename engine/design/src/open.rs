//! Design open path: read the file into the model and build the handle.
// Ported: $SRC packages/engine-ts/src/design/open.ts
// Engine: $FIGCRAFT format::read

use std::sync::{Arc, Mutex};

use vd_contracts::{CancelToken, DesignHandle, EngineError, OpenLimits};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::PictureCache;

use crate::handle::create_design_handle;
use crate::read::read_design_file;

/// What a document shares with its engine.
#[derive(Clone)]
pub struct DesignDeps {
    pub fonts: Arc<FontDb>,
    /// The budget for decoded pictures and their reductions.
    pub pictures: Arc<Mutex<PictureCache>>,
}

/// Opens `FigCraft` bytes (a zip with `document.json`, or the bare JSON) or Figma bytes (a zip with `canvas.fig`, or
/// the bare canvas).
///
/// # Errors
/// A damaged document, a newer file version, a `FigJam` whiteboard, a limit or a cancel.
pub fn open_design(
    bytes: Vec<u8>,
    limits: &OpenLimits,
    deps: DesignDeps,
    cancel: &CancelToken,
) -> Result<Box<dyn DesignHandle>, EngineError> {
    // The model is read here; screens are lowered on first use
    let doc = read_design_file(bytes, limits, cancel)?;
    Ok(create_design_handle(doc, limits, deps))
}
