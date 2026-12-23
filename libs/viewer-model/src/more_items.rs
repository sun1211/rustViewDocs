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
    let next = values.iter().position(|v| *v == current).map_or(0, |i| (i + 1) % values.len());
    values.get(next).copied().unwrap_or(current)
}

fn layout_id(layout: PageLayoutMode) -> &'static str {
    // The key of the shown value
    match layout {
        PageLayoutMode::Continuous => "ui.more.layout-continuous",
        PageLayoutMode::Single => "ui.more.layout-single",
        PageLayoutMode::Facing => "ui.more.layout-facing",
    }
}

fn paper_id(paper: PaperTheme) -> &'static str {
    // The key of the shown value
    match paper {
        PaperTheme::Light => "ui.more.paper-light",
        PaperTheme::Dark => "ui.more.paper-dark",
        PaperTheme::Sepia => "ui.more.paper-sepia",
    }
}

/// Builds rows with translated labels.
struct Rows<'t> {
    t: Translate<'t>,
}

impl Rows<'_> {
    fn text(&self, key: &str) -> String {
        (self.t)(key, &[] as &[(&str, Arg<'_>)])
    }

    fn on_off(&self, on: bool) -> Option<String> {
        Some(self.text(if on { "ui.more.on" } else { "ui.more.off" }))
    }

    fn item(&self, id: &'static str, icon: &'static str, label: &str, action: MoreAction) -> MoreItem {
        MoreItem { id, icon, label: self.text(label), value: None, shortcut: None, action }
    }

    fn layout(&self, view: &ViewSettings) -> MoreItem {
        let action = MoreAction::Layout(cycle(&LAYOUTS, view.layout));
        let value = Some(self.text(layout_id(view.layout)));
        MoreItem { value, ..self.item("layout", "layout", "ui.more.layout", action) }
    }

    fn paper(&self, view: &ViewSettings) -> MoreItem {
        let action = MoreAction::Paper(cycle(&PAPERS, view.paper));
        let value = Some(self.text(paper_id(view.paper)));
        MoreItem { value, ..self.item("paper", "file", "ui.more.paper", action) }
    }

    /// The leading items of a kind.
    fn own(&self, context: &MoreContext<'_>) -> Vec<MoreItem> {
        // Each kind starts with its own items
        // Word: layout and what of the markup shows
        // A sheet has its grid lines
        // Slides have notes and the grid, with their keys
        let view = context.view;
        match context.kind {
            DocumentKind::Word => {
                let markup = MoreAction::Markup(!view.show_markup);
                let codes = MoreAction::FieldCodes(!view.show_field_codes);
                vec![
                    self.layout(view),
                    MoreItem {
                        value: self.on_off(view.show_markup),
                        ..self.item("markup", "eye", "ui.more.markup", markup)
                    },
                    MoreItem {
                        value: self.on_off(view.show_field_codes),
                        ..self.item("field-codes", "list", "ui.more.field-codes", codes)
                    },
                    self.paper(view),
                ]
            }
            // Fixed pages: only their arrangement and the paper theme apply
            DocumentKind::Pdf | DocumentKind::Vector | DocumentKind::Design => {
                vec![self.layout(view), self.paper(view)]
            }
            DocumentKind::Sheet => {
                let lines = MoreAction::Gridlines(!view.show_gridlines);
                let value = self.on_off(view.show_gridlines);
                let mut own = vec![MoreItem { value, ..self.item("gridlines", "grid", "ui.more.gridlines", lines) }];
                // Recalculation only where the platform and engine support it
                if context.capabilities.is_some_and(|c| is_feature_visible(c, ViewerFeature::SheetRecalc)) {
                    own.push(self.item("recalc", "refresh", "ui.more.recalc", MoreAction::Recalc));
                }
                own
            }
            DocumentKind::Slides => {
                let notes = self.item("notes", "notes", "ui.more.notes", MoreAction::Notes);
                let grid = self.item("slide-grid", "grid", "ui.more.slide-grid", MoreAction::SlideGrid);
                vec![
                    MoreItem { shortcut: Some("N"), value: self.on_off(context.notes_open), ..notes },
                    MoreItem { shortcut: Some("G"), ..grid },
                ]
            }
        }
    }

    /// The items every kind shares.
    fn common(&self, context: &MoreContext<'_>) -> Vec<MoreItem> {
        let view = context.view;
        let status = MoreAction::Status(!view.show_status_bar);
        let value = self.on_off(view.show_status_bar);
        let mut items = vec![MoreItem { value, ..self.item("status", "status", "ui.more.status", status) }];
        // An embedding shell follows its host's theme
        if !context.embedded {
            // Before the first launch saved a theme, "light" stands in
            let theme = view.app_theme.unwrap_or(AppTheme::Light);
            let key = if theme == AppTheme::Dark { "ui.more.theme-dark" } else { "ui.more.theme-light" };
            let action = MoreAction::Theme(cycle(&THEMES, theme));
            let value = Some(self.text(key));
            items.push(MoreItem { value, ..self.item("theme", "theme", "ui.more.theme", action) });
        }
        items.push(self.item("properties", "info", "ui.more.properties", MoreAction::Properties));
        items.push(self.item("shortcuts", "keyboard", "ui.more.shortcuts", MoreAction::Shortcuts));
        // The one extra item of an embedding shell
        if context.can_reopen_as_text {
            let action = MoreAction::ReopenAsText;
            items.push(self.item("reopen-as-text", "file", "ui.more.reopen-as-text", action));
        }
        items
    }
}

/// The items of the menu, never more than [`MAX_MORE_ITEMS`].
#[must_use]
pub fn build_more_items(context: &MoreContext<'_>, t: Translate<'_>) -> Vec<MoreItem> {
    // Own items first, so the cap drops shared ones
    let rows = Rows { t };
    let mut items = rows.own(context);
    items.extend(rows.common(context));
    items.truncate(MAX_MORE_ITEMS);
    items
}
