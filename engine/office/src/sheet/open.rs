//! Which reader a sheet format goes to (`$SRC` `sheet/open.ts`).

use std::sync::{Arc, Mutex, Weak};

use vd_contracts::{CivilDateTime, EngineError, OpenLimits, SheetHandle};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::PictureCache;
use vd_engine_base::package::cfb::CompoundFile;
use vd_engine_base::package::opc::{Media, OpcPackage};

use super::handle::create_sheet_handle;
use super::picture::SheetDrawing;
use super::{csv, ods, xls, xlsb, xlsx};

/// What opening needs beside the bytes.
#[derive(Clone)]
pub struct SheetOpen<'a> {
    pub limits: OpenLimits,
    pub password: Option<&'a str>,
    /// A wrapper around the file was already decrypted.
    pub encrypted: bool,
    /// Now, for the formulas of a recalculation: the engine has no clock.
    pub now: CivilDateTime,
    /// For its charts and pictures; the cells are drawn by the app.
    pub fonts: Arc<FontDb>,
    pub pictures: Arc<Mutex<PictureCache>>,
}

/// An open workbook, with the pictures its package keeps when it has one.
pub type Opened = (Box<dyn SheetHandle>, Option<Weak<Media>>);

/// Opens a workbook. `format` is the detected one: "xlsx", "xlsb", "xls", "ods", "csv" or "tsv".
///
/// # Errors
/// As the format's reader.
pub fn open_sheet(format: &str, bytes: Vec<u8>, open: SheetOpen<'_>) -> Result<Opened, EngineError> {
    let limits = open.limits;
    // Package formats share the archive limits
    let mut media = None;
    let mut package = |bytes| -> Result<OpcPackage, EngineError> {
        let package = OpcPackage::open(bytes, limits)?;
        // Held weakly: closing the workbook must free it
        media = Some(Arc::downgrade(package.media()));
        Ok(package)
    };
    let book = match format {
        "xlsx" => xlsx::read_xlsx(package(bytes)?)?,
        "xlsb" => xlsb::read_xlsb(package(bytes)?)?,
        "ods" => ods::read_ods(package(bytes)?)?,
        "xls" => xls::read_xls(&CompoundFile::parse(bytes, limits.max_part_bytes)?, open.password)?,
        // Delimited text may hold a hundred windows' worth of cells
        "csv" => csv::read_csv("csv", &bytes, limits.max_cell_window.saturating_mul(100))?,
        "tsv" => csv::read_csv("tsv", &bytes, limits.max_cell_window.saturating_mul(100))?,
        other => return Err(EngineError::UnsupportedFormat { format: other.to_owned(), legacy: false }),
    };
    let drawing = SheetDrawing::new(open.fonts, open.pictures);
    Ok((create_sheet_handle(book, limits, open.encrypted, open.now, drawing), media))
}
