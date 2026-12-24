//! L3: how each document is looked at: zoom, layout, current page, panels, and which pages are on screen.
//!
//! The UI reports its viewport and draws what stands in the `View` of the document. Everything between is worked out
//! here, so it can be tested without a window: the zoom of a fit, the layout, the scroll position after a change of
//! zoom, and the pictures that `render` has to draw.
// Ported: $SRC packages/core/src/services/view-service.ts, packages/react/src/document-ui-store.ts,
// packages/ui-dom/src/{screens/use-paged.ts,viewers/{paged-viewer,page-frame}.tsx}

mod commands;
mod look;
mod pages;
mod paper;
#[cfg(feature = "ui")]
pub mod ui;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vd_contracts::{
    DocumentOpened, DocumentRevised, ErrorDescription, LinkRegion, PageLayoutMode, PictureItem, SettingsChanged,
    SizePt, TextRun, WordView,
};
use vd_kernel::{CommandRequest, Feature, InstallError, Installer};
use vd_paged_view::layout::{PagedLayout, VisiblePages};
use vd_viewer_model::fit::FitMode;

pub use commands::{GoTo, GoToParams, Panels, PanelsPatch, Sheet, SheetParams, Zoom, ZoomChange, ZoomParams};
pub use look::{MAX_BASE_SIDE, PAGE_GAP_CSS};
pub use pages::{Viewport, ViewportParams, ZOOM_SETTLE};
pub use paper::{Change, ChangeParams, ViewPatch};

use look::{Inputs, Screen};

/// The tab of the sidebar of a paged document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SidebarTab {
    #[default]
    Thumbs,
    Outline,
}

/// Text and links of a page, for selecting, following and screen readers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageContent {
    pub runs: Vec<TextRun>,
    pub links: Vec<LinkRegion>,
}

/// Where the UI has to scroll to. It does so once for each number, before it reports its viewport again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroll {
    pub number: u64,
    pub top_css: f64,
    /// Glide there; `false` keeps the same part in view while the zoom changes.
    pub is_smooth: bool,
}

/// How one document is looked at.
#[derive(Clone, Default)]
pub struct View {
    pub fit: FitMode,
    /// The zoom that is shown, worked out from the fit.
    pub zoom: f64,
    pub mode: PageLayoutMode,
    /// The page or slide being read.
    pub current: u32,
    pub sheet: u32,
    pub sidebar_tab: SidebarTab,
    /// Sheets have a sidebar of their own; the others follow the saved preference.
    pub is_sheet_sidebar_open: bool,
    pub is_notes_open: bool,
    pub is_grid_open: bool,
    /// Of every page or slide; empty until they are known.
    pub sizes: Arc<Vec<SizePt>>,
    pub layout: Arc<PagedLayout>,
    pub visible: Option<VisiblePages>,
    pub scroll: Scroll,
    /// The pictures of the pages on screen and near it, as `render` knows them: whole pages, and tiles above them.
    pub pictures: Arc<Vec<PictureItem>>,
    /// Of the pages on screen, and of those near it that were.
    pub contents: BTreeMap<u32, Arc<PageContent>>,
    /// The pages could not be laid out, or not in the way that was asked for.
    pub failure: Option<ErrorDescription>,
    own: Own,
}

/// The list on its way to a place, in CSS px.
#[derive(Clone, Copy)]
struct Glide {
    to: f64,
    /// The point in the current page that was asked for, in points: another layout has it at another place.
    offset_pt: Option<f64>,
    /// How near it has come.
    nearest: f64,
}

/// What nobody else needs to see.
#[derive(Clone, Default)]
struct Own {
    /// The zoom the user chose, for when no fit is on.
    zoom: f64,
    screen: Screen,
    /// What the layout was made of.
    inputs: Option<Inputs>,
    /// Device pixels per point of the pictures: follows the zoom once that stands still.
    scale: f64,
    /// The scale the timer waits for.
    next_scale: Option<f64>,
    /// The page a glide was sent to stays the current one until the list is there.
    glide: Option<Glide>,
    /// The page to show once there is something to scroll.
    restore: Option<u32>,
    /// Pages whose text is on its way.
    reading: BTreeSet<u32>,
    /// The view that the engine was told last; the document shows it a little later.
    asked: Option<WordView>,
}

pub struct ViewFeature;

impl Feature for ViewFeature {
    fn id(&self) -> &'static str {
        "view"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // One per document
        installer.document_slice(View::default())?;
        commands::install(installer)?;
        pages::install(installer)?;
        paper::install(installer)?;
        installer.on(|view, event: &DocumentOpened, out| {
            // A document that is loaded again goes on where the old one stands, which is still there now
            let old = event.replaces.and_then(|old| view.document::<View>(old));
            let kept = old.map(commands::Kept::of);
            out.push(CommandRequest::of::<commands::Start>(commands::StartParams { doc: event.doc, kept }));
        });
        // Another layout has other pages
        installer.on(|_view, event: &DocumentRevised, out| out.push(CommandRequest::of::<pages::Measure>(event.0)));
        installer.on(|_view, _event: &SettingsChanged, out| out.push(CommandRequest::of::<commands::Relayout>(())));
        Ok(())
    }
}
