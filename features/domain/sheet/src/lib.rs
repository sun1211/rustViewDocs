//! L3: what a workbook shows: the cells around the viewport, the selected cells and what the formula and status bars
//! say about them, jumps to a cell, and recalculation.
//!
//! The UI says which cells of which sheet are on screen; the cells are fetched in tiles, kept within a cap and read by
//! the painter from the state. Which tab is open belongs to `view`: a jump to another sheet asks for it there.
// Ported: $SRC packages/core/src/services/sheet-service.ts, packages/react/src/{sheet-controller,use-sheet}.ts,
// packages/ui-dom/src/screens/sheet-screen.tsx

mod commands;
mod pictures;
mod tiles;
#[cfg(feature = "ui")]
pub mod ui;

use std::collections::BTreeMap;
use std::sync::Arc;

use pictures::Looked;
use vd_contracts::{
    CellInfo, DocumentClosed, DocumentRevised, ErrorDescription, MemoryLevel, MemoryRelease, OpenLimits, SheetObjects,
    SheetPicture, StyleRecord,
};
use vd_grid_view::metrics::GridMetrics;
use vd_grid_view::selection::{CellAddress, SheetSelection, select_cell};
use vd_grid_view::stats::QuickStats;
use vd_kernel::{CommandRequest, Feature, InstallError, Installer};

pub use commands::{GoTo, GoToParams, MAX_STAT_CELLS, Recalc, Select, SelectParams};
pub use pictures::{DrawnPicture, MAX_PICTURE_PIXELS, MAX_PICTURE_SIDE};
pub use tiles::{Look, LookParams, MAX_TILES, Tile, Tiles};

/// What the painter needs of one sheet besides its cells.
pub struct SheetData {
    pub metrics: GridMetrics,
    pub styles: Vec<StyleRecord>,
    pub objects: SheetObjects,
}

/// A cell to bring into view. The UI scrolls to it once for each number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reveal {
    pub number: u64,
    pub cell: CellAddress,
}

/// The sheet of a workbook that is on screen.
#[derive(Clone)]
pub struct SheetView {
    /// The sheet everything here is about; `None` until the UI has shown one.
    pub sheet: Option<u32>,
    /// `None` while it is read.
    pub data: Option<Arc<SheetData>>,
    pub selection: SheetSelection,
    /// The charts and pictures in view, as far as they are drawn.
    pub pictures: Arc<BTreeMap<SheetPicture, DrawnPicture>>,
    /// The formula and the value of the active cell; `None` while they are read.
    pub info: Option<CellInfo>,
    /// Of the selected cells that are loaded; `None` for a single cell and for more than `MAX_STAT_CELLS`.
    pub stats: Option<QuickStats>,
    pub reveal: Reveal,
    pub is_recalculating: bool,
    /// The sheet could not be read, or not be recalculated.
    pub failure: Option<ErrorDescription>,
    /// The sheets that were shown before, so that going back needs no wait.
    read: BTreeMap<u32, Arc<SheetData>>,
    /// The cell to select once its sheet is on screen.
    jump: Option<(u32, CellAddress)>,
    /// The scale that each picture in view was asked for in.
    drawing: BTreeMap<SheetPicture, f64>,
    looked: Looked,
}

impl Default for SheetView {
    fn default() -> Self {
        Self {
            // Nothing is shown and nothing is read
            sheet: None,
            data: None,
            read: BTreeMap::new(),
            // A1, as in every new sheet
            selection: select_cell(CellAddress::default()),
            pictures: Arc::default(),
            drawing: BTreeMap::new(),
            looked: Looked::default(),
            info: None,
            stats: None,
            reveal: Reveal::default(),
            jump: None,
            // Nothing runs
            is_recalculating: false,
            failure: None,
        }
    }
}

pub struct SheetFeature {
    limits: OpenLimits,
}

impl SheetFeature {
    #[must_use]
    pub fn new(limits: OpenLimits) -> Self {
        Self { limits }
    }
}

impl Feature for SheetFeature {
    fn id(&self) -> &'static str {
        "sheet"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // One view per document, one store of cells for all
        installer.document_slice(SheetView::default())?;
        installer.slice(Tiles::new(self.limits))?;
        tiles::install(installer)?;
        pictures::install(installer)?;
        commands::install(installer)?;
        // The cells of another version, and of nobody
        installer.on(|_view, event: &DocumentRevised, out| out.push(CommandRequest::of::<tiles::Again>(event.0)));
        installer.on(|_view, event: &DocumentClosed, out| out.push(CommandRequest::of::<tiles::Forget>(event.0)));
        installer.on(|_view, event: &MemoryRelease, out| {
            // A hidden window keeps the cells: they are small, and reading them again is not
            if event.0 == MemoryLevel::Suspend {
                out.push(CommandRequest::of::<tiles::Release>(()));
            }
        });
        Ok(())
    }
}
