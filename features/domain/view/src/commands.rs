//! What the user does with a document that is open: zoom, go to a page or sheet, open panels.

use serde::{Deserialize, Serialize};
use vd_contracts::{DocId, DocumentKind, OpenDocument, OpenDocuments, Origin, SheetVisibility, ViewSettings};
use vd_kernel::{Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer};
use vd_paged_view::zoom::{clamp_zoom, next_zoom_step, previous_zoom_step};
use vd_viewer_model::fit::FitMode;

use crate::look::mode_of;
use crate::pages::{Measure, document, go_to, internal, show};
use crate::{SidebarTab, View};

/// Where the reader was in the version of a document that is loaded again.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Kept {
    fit: FitMode,
    zoom: f64,
    current: u32,
    sheet: u32,
}

impl Kept {
    pub(crate) fn of(view: &View) -> Self {
        Self { fit: view.fit, zoom: view.own.zoom, current: view.current, sheet: view.sheet }
    }

    /// Pages are fitted to the width, whole pictures to the window, sheets have no fit.
    fn first_look(document: &OpenDocument) -> Self {
        let fit = match document.kind {
            DocumentKind::Word | DocumentKind::Pdf => FitMode::Width,
            DocumentKind::Slides | DocumentKind::Vector | DocumentKind::Design => FitMode::Page,
            DocumentKind::Sheet => FitMode::None,
        };
        // The first tab that can be seen
        let sheet = document.sheets.iter().position(|sheet| sheet.visibility == SheetVisibility::Visible);
        // From the start, at full size
        Self { fit, zoom: 1.0, current: 0, sheet: sheet.and_then(|at| u32::try_from(at).ok()).unwrap_or(0) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct StartParams {
    pub doc: DocId,
    pub kept: Option<Kept>,
}

/// A document has opened.
pub(crate) struct Start;

impl Command for Start {
    const ID: &'static str = "view.start";
    type Params = StartParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, StartParams { doc, kept }: StartParams) -> Result<(), CommandError> {
        // Closed again before its turn came
        let Ok(document) = document(ctx, doc) else { return Ok(()) };
        // Where it was before, or the first look
        let preferred = ctx.slice::<ViewSettings>()?.layout;
        let kept = kept.unwrap_or_else(|| Kept::first_look(&document));
        // The choices first; pages come with the sizes
        let view = ctx.document_mut::<View>(doc)?;
        (view.fit, view.zoom, view.own.zoom) = (kept.fit, kept.zoom, kept.zoom);
        // The new version may have fewer sheets
        let last = u32::try_from(document.sheets.len()).unwrap_or(u32::MAX).saturating_sub(1);
        (view.current, view.sheet) = (kept.current, kept.sheet.min(last));
        // The first page is where a document starts anyway
        view.own.restore = Some(kept.current).filter(|page| *page > 0);
        view.mode = mode_of(document.kind, preferred);
        // Sheets have no pages to measure
        if document.kind != DocumentKind::Sheet {
            ctx.enqueue(CommandRequest::of::<Measure>(doc));
        }
        Ok(())
    }
}

/// The preferences changed: the way pages are laid out is one of them.
pub(crate) struct Relayout;

impl Command for Relayout {
    const ID: &'static str = "view.relayout";
    type Params = ();
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Event])
    }

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        let preferred = ctx.slice::<ViewSettings>()?.layout;
        let documents = ctx.slice::<OpenDocuments>()?.list.clone();
        // Every open document follows, also those behind
        for document in documents {
            let view = ctx.document_mut::<View>(document.id)?;
            let mode = mode_of(document.kind, preferred);
            // The page being read stays the one being read
            if view.mode != mode {
                view.mode = mode;
                view.own.restore = Some(view.current);
                show(ctx, document.id)?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ZoomChange {
    /// To the next step.
    In,
    /// To the step before.
    Out,
    /// A wheel or a pinch.
    By(f64),
    To(f64),
    Fit(FitMode),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZoomParams {
    pub doc: DocId,
    pub change: ZoomChange,
}

pub struct Zoom;

impl Command for Zoom {
    const ID: &'static str = "view.zoom";
    type Params = ZoomParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, ZoomParams { doc, change }: ZoomParams) -> Result<(), CommandError> {
        let view = ctx.document_mut::<View>(doc)?;
        // Steps start from what is shown, also when a fit chose it
        let zoom = match change {
            ZoomChange::In => next_zoom_step(view.zoom),
            ZoomChange::Out => previous_zoom_step(view.zoom),
            ZoomChange::By(factor) => view.zoom * factor,
            ZoomChange::To(zoom) => zoom,
            // The zoom of before comes back when the fit is taken off
            ZoomChange::Fit(fit) => {
                view.fit = fit;
                return show_or_keep(ctx, doc);
            }
        };
        // Brought into its limits where it is shown
        (view.fit, view.own.zoom) = (FitMode::None, zoom);
        show_or_keep(ctx, doc)
    }
}

/// `show`, or without pages (a sheet, or before the first frame) only the zoom.
fn show_or_keep(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    let view = ctx.document_mut::<View>(doc)?;
    // Nothing to fit to: the zoom of the user is the zoom
    if !view.is_ready() {
        view.zoom = clamp_zoom(view.own.zoom);
    }
    show(ctx, doc)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoToParams {
    pub doc: DocId,
    /// One past the end means the last.
    pub page: u32,
    /// A point below the top of the page to bring into view, in points of the page (a search hit).
    #[serde(default)]
    pub offset_pt: Option<f64>,
    #[serde(default)]
    pub is_smooth: bool,
}

/// Shows a page or slide.
pub struct GoTo;

impl Command for GoTo {
    const ID: &'static str = "view.goTo";
    type Params = GoToParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, params: GoToParams) -> Result<(), CommandError> {
        let GoToParams { doc, page, offset_pt, is_smooth } = params;
        let view = ctx.document_mut::<View>(doc)?;
        // Before the pages are known it is where the document will start
        if !view.is_ready() {
            view.own.restore = Some(page);
            return Ok(());
        }
        // The scroll position first, then what is there
        go_to(view, page, offset_pt, is_smooth);
        show(ctx, doc)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetParams {
    pub doc: DocId,
    /// One past the end means the last.
    pub sheet: u32,
}

/// Shows a sheet of a workbook.
pub struct Sheet;

impl Command for Sheet {
    const ID: &'static str = "view.sheet";
    type Params = SheetParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, SheetParams { doc, sheet }: SheetParams) -> Result<(), CommandError> {
        // The tab may have been one of an older version
        let count = document(ctx, doc)?.sheets.len();
        let last = u32::try_from(count).unwrap_or(u32::MAX).saturating_sub(1);
        ctx.document_mut::<View>(doc)?.sheet = sheet.min(last);
        Ok(())
    }
}

/// Panels to open, close or switch; `None` leaves one as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PanelsPatch {
    pub doc: DocId,
    #[serde(default)]
    pub sidebar_tab: Option<SidebarTab>,
    #[serde(default)]
    pub sheet_sidebar: Option<bool>,
    #[serde(default)]
    pub notes: Option<bool>,
    #[serde(default)]
    pub grid: Option<bool>,
}

impl PanelsPatch {
    /// Changes nothing yet.
    #[must_use]
    pub fn of(doc: DocId) -> Self {
        Self { doc, sidebar_tab: None, sheet_sidebar: None, notes: None, grid: None }
    }
}

pub struct Panels;

impl Command for Panels {
    const ID: &'static str = "view.panels";
    type Params = PanelsPatch;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, patch: PanelsPatch) -> Result<(), CommandError> {
        let view = ctx.document_mut::<View>(patch.doc)?;
        // Each on its own
        view.sidebar_tab = patch.sidebar_tab.unwrap_or(view.sidebar_tab);
        view.is_sheet_sidebar_open = patch.sheet_sidebar.unwrap_or(view.is_sheet_sidebar_open);
        view.is_notes_open = patch.notes.unwrap_or(view.is_notes_open);
        view.is_grid_open = patch.grid.unwrap_or(view.is_grid_open);
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    // What events ask for
    installer.command::<Start>()?;
    installer.command::<Relayout>()?;
    // What the user asks for
    installer.command::<Zoom>()?;
    installer.command::<GoTo>()?;
    installer.command::<Sheet>()?;
    installer.command::<Panels>()
}
