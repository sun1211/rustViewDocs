//! The strip of open documents, and the banner of one whose file has changed.
// Ported: $SRC packages/ui-dom/src/components/document-tabs.tsx, `getTabs` of screens/viewer-app.tsx, `renderBanner` of
// screens/chrome.tsx

use eframe::egui::Ui;
use vd_contracts::{DocId, OpenDocuments};
use vd_kernel::i18n::t;
use vd_kernel::{CommandRequest, ReadView};
use vd_ui_kit::Intents;
use vd_ui_kit::widgets::{
    Banner, BannerEvent, DocumentTab, DocumentTabs, DocumentTabsEvent, Look, render_banner, render_document_tabs,
    render_loading_bar,
};

use crate::{Activate, Close, DismissChange, OpenState, Reload};

/// One tab for each open document, in the order they were opened, and the names of the files that are still opening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabsVm {
    pub tabs: Vec<DocumentTab>,
    pub opening: Vec<String>,
}

/// `None` on the home screen: there is nothing to switch between.
#[must_use]
pub fn tabs_vm(view: &ReadView) -> Option<TabsVm> {
    let documents = view.slice::<OpenDocuments>()?;
    let active = documents.active?;
    let tabs = documents.list.iter().map(|document| DocumentTab {
        id: document.id.0.to_string(),
        name: document.name.clone(),
        kind: document.kind,
        // Exactly one
        active: document.id == active,
        changed: document.changed_on_disk,
    });
    // They have no document yet
    let opening = view.slice::<OpenState>().map(|state| &state.opening[..]).unwrap_or_default();
    Some(TabsVm { tabs: tabs.collect(), opening: opening.iter().map(|file| file.file_name.clone()).collect() })
}

/// The strip above the top bar. Answers whether "+" was clicked: only the window can show the file picker.
pub fn render_tabs(ui: &mut Ui, look: Look, vm: &TabsVm, is_phone: bool, out: &mut Intents) -> bool {
    let strip = DocumentTabs { tabs: &vm.tabs, opening: &vm.opening, phone: is_phone };
    let mut events = Vec::new();
    render_document_tabs(ui, look, &strip, &mut events);
    // The rest are commands
    out.extend(events.iter().filter_map(request_of));
    events.contains(&DocumentTabsEvent::Add)
}

fn request_of(event: &DocumentTabsEvent) -> Option<CommandRequest> {
    // The ids are those of `tabs_vm`
    let doc = |id: &str| id.parse().ok().map(DocId);
    match event {
        DocumentTabsEvent::Activate(id) => doc(id).map(CommandRequest::of::<Activate>),
        DocumentTabsEvent::Close(id) => doc(id).map(CommandRequest::of::<Close>),
        DocumentTabsEvent::Add => None,
    }
}

/// What stands between the top bar and a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerVm {
    /// Another file is being opened.
    Opening,
    /// The file was changed by another program.
    Changed,
}

/// `None` most of the time: nothing stands there.
#[must_use]
pub fn banner_vm(view: &ReadView, doc: DocId) -> Option<BannerVm> {
    // The progress has the place first
    if view.slice::<OpenState>().is_some_and(|state| !state.opening.is_empty()) {
        return Some(BannerVm::Opening);
    }
    let document = view.slice::<OpenDocuments>()?.get(doc)?;
    document.changed_on_disk.then_some(BannerVm::Changed)
}

pub fn render_document_banner(ui: &mut Ui, look: Look, vm: BannerVm, doc: DocId, is_phone: bool, out: &mut Intents) {
    // One place for both
    match vm {
        BannerVm::Opening => render_opening_bar(ui, look),
        BannerVm::Changed => render_changed_banner(ui, look, doc, is_phone, out),
    }
}

fn render_opening_bar(ui: &mut Ui, look: Look) {
    // Nobody knows how long it takes
    render_loading_bar(ui, look, None);
}

/// "This file changed on disk", with Reload. The document can be read on.
fn render_changed_banner(ui: &mut Ui, look: Look, doc: DocId, is_phone: bool, out: &mut Intents) {
    let (text, action) = (t("ui.changed.text", &[]), t("ui.reload", &[]));
    let event = render_banner(ui, look, &Banner { text: &text, action: &action, phone: is_phone });
    // Nothing is loaded again unless the user wants it
    out.extend(event.map(|event| request_of_banner(event, doc)));
}

fn request_of_banner(event: BannerEvent, doc: DocId) -> CommandRequest {
    // Dismissed, the version on screen stays
    match event {
        BannerEvent::Action => CommandRequest::of::<Reload>(doc),
        BannerEvent::Dismiss => CommandRequest::of::<DismissChange>(doc),
    }
}
