//! The menu bar (`$SRC` `main/menu.ts`). The words and keys of the entries that `$SRC` takes from Electron are those of
//! its `electron_api_menu_roles.cc`. They are English in every language there, so they are no messages.

use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::os::OperatingSystem;
use eframe::egui::{Context, Event, Key, Modifiers, ViewportCommand};
use vd_platform::{LogLevel, Menu, MenuItem, MenuModel, Platform};
use vd_ui_kit::repaint::{Reason, repaint};

/// An entry of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Open,
    Close,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    FullScreen,
    Minimize,
    /// Does something on macOS only, where the system does it.
    Zoom,
}

/// Every entry with its id.
const ENTRIES: [(Entry, &str); 12] = [
    (Entry::Open, "open"),
    (Entry::Close, "window.close"),
    (Entry::Undo, "edit.undo"),
    (Entry::Redo, "edit.redo"),
    (Entry::Cut, "edit.cut"),
    (Entry::Copy, "edit.copy"),
    (Entry::Paste, "edit.paste"),
    (Entry::Delete, "edit.delete"),
    (Entry::SelectAll, "edit.selectAll"),
    (Entry::FullScreen, "fullscreen"),
    (Entry::Minimize, "window.minimize"),
    (Entry::Zoom, "window.zoom"),
];

impl Entry {
    pub(crate) fn of(id: &str) -> Option<Self> {
        ENTRIES.iter().find(|(_, have)| *have == id).map(|(entry, _)| *entry)
    }

    fn item(self, label: &str, accelerator: &str) -> MenuItem {
        let id = ENTRIES.iter().find(|(entry, _)| *entry == self).map_or("", |(_, id)| id);
        // No key is no text to show
        let accelerator = (!accelerator.is_empty()).then(|| accelerator.to_owned());
        MenuItem::Command { id: id.to_owned(), label: label.to_owned(), accelerator }
    }
}

pub(crate) fn is_full_screen(ctx: &Context) -> bool {
    ctx.input(|input| input.viewport().fullscreen) == Some(true)
}

/// The menu bar of the window and the clicks that come from it.
pub(crate) struct MenuBar {
    /// What it was last told; `None` before the first frame, when there may be no window yet.
    is_shown: Option<bool>,
    send: Sender<String>,
    clicks: Receiver<String>,
}

impl MenuBar {
    pub(crate) fn new() -> Self {
        let (send, clicks) = channel();
        Self { is_shown: None, send, clicks }
    }

    /// A window in full screen has no menu bar, as in Electron (`NativeWindowViews::SetFullScreen`).
    pub(crate) fn follow(&mut self, ctx: &Context, platform: &Platform) {
        let is_shown = !is_full_screen(ctx);
        if self.is_shown == Some(is_shown) {
            return;
        }
        // Also when it fails: asking in every frame would not help
        self.is_shown = Some(is_shown);
        let os = ctx.os();
        let menu = if is_shown {
            model(os == OperatingSystem::Mac, os == OperatingSystem::Windows)
        } else {
            MenuModel { menus: Vec::new() }
        };
        let (send, waker) = (self.send.clone(), ctx.clone());
        // The window sleeps while the menu is open
        let on_click = move |id| {
            send.send(id).ok();
            repaint(&waker, Reason::Message);
        };
        if let Err(error) = platform.menu.install(&menu, Box::new(on_click)) {
            // Every entry has a key or a button too
            platform.log.write(LogLevel::Info, &format!("no menu bar: {}", error.kind()));
        }
    }

    /// What was clicked since the last frame.
    pub(crate) fn clicked(&self) -> Vec<Entry> {
        self.clicks.try_iter().filter_map(|id| Entry::of(&id)).collect()
    }
}

/// The whole bar. macOS adds the menu of the app itself, which is part of its platform code.
pub(crate) fn model(is_mac: bool, is_windows: bool) -> MenuModel {
    // Ctrl+W closes a tab, so the window has the longer chord
    let close = match (is_mac, is_windows) {
        (true, _) => Entry::Close.item("Close Window", "Shift+CmdOrCtrl+W"),
        (_, true) => Entry::Close.item("Exit", ""),
        _ => Entry::Close.item("Quit", "CmdOrCtrl+Q"),
    };
    // Every menu has a name and its entries, nothing more
    let menu = |label: &str, items| Menu { label: label.to_owned(), items };
    // The order of `$SRC`, menu by menu
    MenuModel {
        menus: vec![
            menu("File", vec![Entry::Open.item("Open…", "CmdOrCtrl+O"), MenuItem::Separator, close]),
            menu("Edit", edit(is_mac, is_windows)),
            menu(
                "View",
                vec![Entry::FullScreen.item("Toggle Full Screen", if is_mac { "Control+Command+F" } else { "F11" })],
            ),
            menu("Window", vec![Entry::Minimize.item("Minimize", "CmdOrCtrl+M"), Entry::Zoom.item("Zoom", "")]),
        ],
    }
}

/// The text fields need these; macOS gives its own fields no copy and paste without them.
fn edit(is_mac: bool, is_windows: bool) -> Vec<MenuItem> {
    let mut items = vec![
        Entry::Undo.item("Undo", "CmdOrCtrl+Z"),
        Entry::Redo.item("Redo", if is_windows { "Ctrl+Y" } else { "Shift+CmdOrCtrl+Z" }),
        MenuItem::Separator,
        // To and from the clipboard
        Entry::Cut.item("Cut", "CmdOrCtrl+X"),
        Entry::Copy.item("Copy", "CmdOrCtrl+C"),
        Entry::Paste.item("Paste", "CmdOrCtrl+V"),
        Entry::Delete.item("Delete", ""),
    ];
    // macOS has no line here
    items.extend((!is_mac).then_some(MenuItem::Separator));
    items.push(Entry::SelectAll.item("Select All", "CmdOrCtrl+A"));
    items
}

/// Lets a click of the Edit menu do what its key does in the field with the focus, before the fields are drawn.
pub(crate) fn edit_as_typed(ctx: &Context, entry: Entry) {
    let key = |key, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    let event = match entry {
        Entry::Undo => key(Key::Z, Modifiers::COMMAND),
        Entry::Redo => key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
        Entry::Cut => Event::Cut,
        // The viewer copies too when no text of a field is selected
        Entry::Copy => Event::Copy,
        Entry::Delete => key(Key::Delete, Modifiers::NONE),
        Entry::SelectAll => key(Key::A, Modifiers::COMMAND),
        // The window reads the clipboard and sends the text back
        Entry::Paste => return ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
        _ => return,
    };
    ctx.input_mut(|input| input.events.push(event));
}
