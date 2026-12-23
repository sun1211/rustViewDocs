//! The find bar (port of `SearchBar` in `$SRC` `components/bars.tsx`): field, "3 of 17", previous and next, match case.

use eframe::egui::accesskit::{Live, Role};
use eframe::egui::{Sense, Ui, vec2};
use vd_kernel::i18n::{Param, t};

use super::css::Css;
use super::draw::{describe, in_row, layout_line, note, paint_text};
use super::layout::{BarNode, bar, give_way, split};
use super::pill::render_text_button;
use super::{
    FieldEvent, IconButton, Look, SearchField, TestId, render_checkbox, render_icon_button, render_search_field,
};
use crate::icons::{IconName, paint};
use crate::style::app::{VD_BAR_PHONE, VD_SEARCH_SUGGEST, VD_SEARCH_SUGGESTION, VD_SEARCH_SUGGESTION_HOVER};
use crate::style::{VD_ICON, VD_SEARCH, VD_SEARCH_COUNT, VD_SEARCH_COUNT_IS_NONE, VD_SEARCH_FIELD, VD_SEARCH_ICON};

/// The find bar as it is.
#[derive(Debug, Clone, Copy)]
pub struct SearchBar<'a> {
    pub query: &'a str,
    pub match_case: bool,
    pub total: u32,
    /// The current hit, from 0
    pub position: Option<u32>,
    pub searching: bool,
    /// The sheet of the current hit
    pub place: Option<&'a str>,
    /// Words of this document that are close to the query, offered when nothing was found
    pub suggestions: &'a [String],
    /// Below 768 px: full width and flat
    pub phone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchBarEvent {
    Query(String),
    MatchCase(bool),
    Next,
    Previous,
    /// A word that is offered instead of the query
    Suggestion(String),
    Close,
}

impl From<FieldEvent> for SearchBarEvent {
    fn from(event: FieldEvent) -> Self {
        // The keys of the field do what the buttons do
        match event {
            FieldEvent::Query(query) => SearchBarEvent::Query(query),
            FieldEvent::Next => SearchBarEvent::Next,
            FieldEvent::Previous => SearchBarEvent::Previous,
            FieldEvent::Close => SearchBarEvent::Close,
        }
    }
}

/// Whether a finished search found nothing.
fn shows_none(search: &SearchBar<'_>) -> bool {
    !search.query.trim().is_empty() && !search.searching && search.total == 0
}

/// "3 of 17", "3 of 17 in Sheet2", "No results", or nothing without a query and while the first hits are awaited.
fn count_text(search: &SearchBar<'_>) -> String {
    if search.query.trim().is_empty() {
        return String::new();
    }
    if search.total == 0 {
        // Said in words, never by colour alone
        return if shows_none(search) { t("ui.search.none", &[]) } else { String::new() };
    }
    let current = search.position.map_or(0, |position| i64::from(position) + 1);
    let total = Param::Int(i64::from(search.total));
    let count = t("ui.search.count", &[("current", Param::Int(current)), ("total", total)]);
    // Only a workbook has hits in several places
    let place = search.place.map(|sheet| t("ui.search.in-sheet", &[("sheet", Param::Text(sheet))]));
    [Some(count), place].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

/// The words offered: only after "No results", else they would be noise.
fn offered<'a>(search: &SearchBar<'a>) -> &'a [String] {
    if shows_none(search) { search.suggestions } else { &[] }
}

/// The bar under the top bar. The field has the focus when it opens.
pub fn render_search_bar(ui: &mut Ui, look: Look, search: &SearchBar<'_>, out: &mut Vec<SearchBarEvent>) {
    let css = Css::new(&[&VD_SEARCH]).when(search.phone, &VD_BAR_PHONE);
    let name = t("ui.search.label", &[]);
    let node = BarNode { test_id: "search-bar", role: Role::Search, name: &name };
    // All of it at the left, only the closing cross at the right edge
    let ((found, closed), _) = bar(ui, &css, look, &node, css.height(), |ui| {
        let close = IconButton::new("search-close", IconName::Close, t("ui.search.close", &[])).shortcut("Esc");
        split(ui, "close", |ui| render_search(ui, look, search), |ui| render_icon_button(ui, look, &close).clicked())
    });
    // In the order they stand
    out.extend(found);
    out.extend(closed.then_some(SearchBarEvent::Close));
}

/// A phone gives the field all the room there is.
fn field_width(phone: bool) -> f32 {
    if phone { f32::INFINITY } else { Css::new(&[&VD_SEARCH_FIELD]).basis() }
}

/// Icon, field, and what tells about the hits.
fn render_search(ui: &mut Ui, look: Look, search: &SearchBar<'_>) -> Vec<SearchBarEvent> {
    let icon = Css::new(&[&VD_ICON, &VD_SEARCH_ICON]);
    let (rect, _) = ui.allocate_exact_size(icon.size(), Sense::hover());
    paint(ui.painter(), rect, icon.width(), icon.ink(look), IconName::Search);
    // The field gives way to the count and the buttons
    let most = field_width(search.phone);
    let mut typed = Vec::new();
    let field = |ui: &mut Ui, width: f32| {
        render_search_field(ui, look, &SearchField { query: search.query, width }, &mut typed);
    };
    let ((), hits) = give_way(ui, "hits", most, field, |ui| render_hits(ui, look, search));
    // The keys of the field first
    typed.into_iter().map(SearchBarEvent::from).chain(hits).collect()
}

/// Count, suggestions, previous, next, match case.
fn render_hits(ui: &mut Ui, look: Look, search: &SearchBar<'_>) -> Vec<SearchBarEvent> {
    render_count(ui, look, search);
    let mut events = Vec::new();
    // Words of the document instead of a dead end
    if !offered(search).is_empty() {
        render_suggestions(ui, look, offered(search), &mut events);
    }
    // Without hits there is nothing to step to
    let step = |id: &'static str, icon, key: &str, shortcut| IconButton {
        enabled: search.total > 0,
        ..IconButton::new(id, icon, t(key, &[])).shortcut(shortcut)
    };
    let previous = step("search-previous", IconName::Up, "ui.search.previous", "Shift+Enter");
    let next = step("search-next", IconName::Down, "ui.search.next", "Enter");
    events.extend(render_icon_button(ui, look, &previous).clicked().then_some(SearchBarEvent::Previous));
    events.extend(render_icon_button(ui, look, &next).clicked().then_some(SearchBarEvent::Next));
    // Capital letters count when it is ticked
    let label = t("ui.search.match-case", &[]);
    let toggled = render_checkbox(ui, look, &TestId::from("search-match-case"), &label, search.match_case);
    events.extend(toggled.map(SearchBarEvent::MatchCase));
    events
}

fn render_count(ui: &mut Ui, look: Look, search: &SearchBar<'_>) {
    let css = Css::new(&[&VD_SEARCH_COUNT]).when(shows_none(search), &VD_SEARCH_COUNT_IS_NONE);
    let text = count_text(search);
    let galley = layout_line(ui, &css, look, &text);
    // The place stays as wide as "3 of 17", so the buttons do not move while hits come in
    let size = vec2(galley.size().x.max(css.min_width()), galley.size().y);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    paint_text(ui.painter(), in_row(rect, rect.left(), galley.size()).min, galley);
    // Read out as it changes
    let response = note(ui, rect, &TestId::from("search-count"), Role::Status, &text);
    describe(ui, response.id, |node| node.set_live(Live::Polite));
}

/// "Did you mean", then the words as buttons.
fn render_suggestions(ui: &mut Ui, look: Look, words: &[String], out: &mut Vec<SearchBarEvent>) {
    let css = Css::new(&[&VD_SEARCH_SUGGEST]);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = css.gap();
        // The question before the words
        let galley = layout_line(ui, &css, look, &t("ui.search.suggest", &[]));
        let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
        paint_text(ui.painter(), rect.min, galley);
        note(ui, rect, &TestId::from("search-suggestions"), Role::Label, &t("ui.search.suggest", &[]));
        // Two words may be the same text only by mistake; the place keeps them apart
        for (index, word) in words.iter().enumerate() {
            let css = [Css::new(&[&VD_SEARCH_SUGGESTION]), Css::new(&[&VD_SEARCH_SUGGESTION_HOVER])];
            let clicked = ui.push_id(index, |ui| render_text_button(ui, look, "search-suggestion", word, &css)).inner;
            out.extend(clicked.clicked().then(|| SearchBarEvent::Suggestion(word.clone())));
        }
    });
}
