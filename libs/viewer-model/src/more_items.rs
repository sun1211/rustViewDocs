//! The More menu (`$SRC` `logic/more-items.ts`): at most eight items, chosen by kind and capability.

use crate::capabilities::{PlatformCapabilities, ViewerFeature, is_feature_visible};
use crate::{Arg, Translate};
use vd_contracts::{AppTheme, DocumentKind, PageLayoutMode, PaperTheme, ViewSettings};

/// Hard cap of the design.
pub const MAX_MORE_ITEMS: usize = 8;

const LAYOUTS: [PageLayoutMode; 3] = [PageLayoutMode::Continuous, PageLayoutMode::Single, PageLayoutMode::Facing];
const PAPERS: [PaperTheme; 3] = [PaperTheme::Light, PaperTheme::Dark, PaperTheme::Sepia];
const THEMES: [AppTheme; 2] = [AppTheme::Light, AppTheme::Dark];

/// What choosing an item does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoreAction {
    Layout(PageLayoutMode),
    Markup(bool),
    FieldCodes(bool),
    Paper(PaperTheme),
    Gridlines(bool),
    Recalc,
    Notes,
    SlideGrid,
    Status(bool),
    Theme(AppTheme),
    Properties,
    Shortcuts,
    ReopenAsText,
}

/// One row of the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoreItem {
    pub id: &'static str,
    /// The `$SRC` icon name.
    pub icon: &'static str,
    pub label: String,
    /// The current value shown on the right.
    pub value: Option<String>,
    pub shortcut: Option<&'static str>,
    pub action: MoreAction,
}

/// Everything the list depends on.
#[derive(Clone, Copy, Debug)]
pub struct MoreContext<'a> {
    pub kind: DocumentKind,
    pub view: &'a ViewSettings,
    pub capabilities: Option<&'a PlatformCapabilities>,
    pub notes_open: bool,
    /// An embedding shell owns the theme.
    pub embedded: bool,
    /// The host can reopen the file in its text editor.
    pub can_reopen_as_text: bool,
}

/// The next value of a short list; an unknown value goes to the first.
#[must_use]
pub fn cycle<T: Copy + PartialEq>(values: &[T], current: T) -> T {
    todo!()
}

fn layout_id(layout: PageLayoutMode) -> &'static str {
    todo!()
}

fn paper_id(paper: PaperTheme) -> &'static str {
    todo!()
}

/// Builds rows with translated labels.
struct Rows<'t> {
    t: Translate<'t>,
}

impl Rows<'_> {
    fn text(&self, key: &str) -> String {
        todo!()
    }

    fn on_off(&self, on: bool) -> Option<String> {
        todo!()
    }

    fn item(&self, id: &'static str, icon: &'static str, label: &str, action: MoreAction) -> MoreItem {
        todo!()
    }

    fn layout(&self, view: &ViewSettings) -> MoreItem {
        todo!()
    }

    fn paper(&self, view: &ViewSettings) -> MoreItem {
        todo!()
    }

    /// The leading items of a kind.
    fn own(&self, context: &MoreContext<'_>) -> Vec<MoreItem> {
        todo!()
    }

    /// The items every kind shares.
    fn common(&self, context: &MoreContext<'_>) -> Vec<MoreItem> {
        todo!()
    }
}

/// The items of the menu, never more than [`MAX_MORE_ITEMS`].
#[must_use]
pub fn build_more_items(context: &MoreContext<'_>, t: Translate<'_>) -> Vec<MoreItem> {
    todo!()
}
