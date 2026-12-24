//! The outline in the sidebar: a filter, and the headings as a tree that follows the page being read.
// Ported: $SRC packages/ui-dom/src/screens/word-screen.tsx (`renderSidebarBody`, `renderOutlineBody`)

use std::collections::HashSet;

use eframe::egui::Ui;
use vd_contracts::DocId;
use vd_kernel::ReadView;
use vd_kernel::i18n::t;
use vd_search::filter_outline;
use vd_ui_kit::widgets::{Look, OutlineEvent, TestId, render_outline, render_outline_filter, render_sidebar_text};
use vd_viewer_model::outline::{OutlineRow, active_outline_key, flatten_outline_rows};

use crate::Outline;

/// What only the window knows: the filter and the headings that are closed. Another document starts afresh.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutlineUi {
    doc: Option<DocId>,
    filter: String,
    collapsed: HashSet<String>,
}

/// What the panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlineState {
    /// Being read, or there are rows.
    Rows,
    /// The document has no headings: nothing to filter either.
    Empty,
    /// No heading fits the filter.
    NoMatch,
}

/// The outline of a document as it is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineVm {
    pub state: OutlineState,
    pub filter: String,
    pub rows: Vec<OutlineRow>,
    /// The heading of the page being read.
    pub active: Option<String>,
}

/// `current` is the page being read.
#[must_use]
pub fn outline_vm(view: &ReadView, ui: &mut OutlineUi, doc: DocId, current: u32) -> OutlineVm {
    // 1. Closed headings are known by their place, which says nothing about another document
    if ui.doc != Some(doc) {
        *ui = OutlineUi { doc: Some(doc), ..OutlineUi::default() };
    }
    let items = view.document::<Outline>(doc).and_then(|outline| outline.items.clone());
    let is_filtered = !ui.filter.trim().is_empty();
    // 2. Every heading that was found is seen, also below a closed one
    let none = HashSet::new();
    let collapsed = if is_filtered { &none } else { &ui.collapsed };
    let shown = filter_outline(items.as_ref().map_or(&[][..], |items| items.as_slice()), &ui.filter);
    let rows = flatten_outline_rows(&shown, collapsed);
    // 3. An outline that is still being read is not an empty one
    let state = match (rows.is_empty(), is_filtered) {
        (true, true) => OutlineState::NoMatch,
        (true, false) if items.is_some() => OutlineState::Empty,
        _ => OutlineState::Rows,
    };
    let active = active_outline_key(&rows, current).map(str::to_owned);
    OutlineVm { state, filter: ui.filter.clone(), rows, active }
}

/// Draws the panel. Answers the page of the heading that was chosen.
pub fn render_outline_panel(ui: &mut Ui, look: Look, vm: &OutlineVm, state: &mut OutlineUi) -> Option<u32> {
    // Without headings there is nothing to filter
    match vm.state {
        OutlineState::Empty => render_note(ui, look, "outline-empty", "ui.outline.empty"),
        OutlineState::NoMatch => render_filtered(ui, look, vm, state, render_no_match),
        OutlineState::Rows => render_filtered(ui, look, vm, state, render_rows),
    }
}

fn render_note(ui: &mut Ui, look: Look, test_id: &'static str, key: &str) -> Option<u32> {
    render_sidebar_text(ui, look, &TestId::from(test_id), &t(key, &[]));
    None
}

fn render_no_match(ui: &mut Ui, look: Look, _vm: &OutlineVm, _state: &mut OutlineUi) -> Option<u32> {
    render_note(ui, look, "outline-filter-none", "ui.outline.filter-none")
}

fn render_rows(ui: &mut Ui, look: Look, vm: &OutlineVm, state: &mut OutlineUi) -> Option<u32> {
    let mut events = Vec::new();
    render_outline(ui, look, &vm.rows, vm.active.as_deref(), &mut events);
    // At most one click in a frame
    events.into_iter().find_map(|event| state.answer(event, &vm.rows))
}

/// The filter, and below it what it leaves.
fn render_filtered(
    ui: &mut Ui,
    look: Look,
    vm: &OutlineVm,
    state: &mut OutlineUi,
    below: impl FnOnce(&mut Ui, Look, &OutlineVm, &mut OutlineUi) -> Option<u32>,
) -> Option<u32> {
    let typed = render_outline_filter(ui, look, &vm.filter);
    let page = below(ui, look, vm, state);
    // It takes effect in the next frame
    state.filter = typed.unwrap_or_else(|| vm.filter.clone());
    page
}

impl OutlineUi {
    /// Opens or closes a heading, or tells the page to go to.
    fn answer(&mut self, event: OutlineEvent, rows: &[OutlineRow]) -> Option<u32> {
        match event {
            // The page of the heading
            OutlineEvent::Select(key) => rows.iter().find(|row| row.key == key).map(|row| row.target.index),
            OutlineEvent::Toggle(key) => {
                // In the set means closed
                if !self.collapsed.remove(&key) {
                    self.collapsed.insert(key);
                }
                None
            }
        }
    }
}
