//! `NativeMenu`: the installed model and its clicks.

use std::sync::mpsc::channel;

use vd_platform::fake::FakeNativeMenu;
use vd_platform::native::UnsupportedNativeMenu;
use vd_platform::{Menu, MenuItem, MenuModel, NativeMenu};

use crate::unsupported;

fn model() -> MenuModel {
    // The File menu of `$SRC` `main/menu.ts`, shortened
    let open = MenuItem::Command {
        id: "documents.open".into(),
        label: "Open…".into(),
        accelerator: Some("CmdOrCtrl+O".into()),
    };
    MenuModel { menus: vec![Menu { label: "File".into(), items: vec![open, MenuItem::Separator] }] }
}

#[test]
fn the_fake_keeps_the_menu_and_sends_clicks_of_its_entries_only() {
    let menu = FakeNativeMenu::default();
    let (send, clicks) = channel();
    menu.install(&model(), Box::new(move |id| send.send(id).unwrap())).unwrap();
    // An entry of the menu
    menu.click("documents.open");
    // Not an entry of this menu
    menu.click("view.zoomIn");
    assert_eq!(clicks.try_iter().collect::<Vec<_>>(), ["documents.open"]);
    assert_eq!(menu.installed(), [model()]);
}

#[test]
fn the_native_menu_is_not_supported_yet() {
    assert_eq!(UnsupportedNativeMenu.install(&model(), Box::new(|_| {})), unsupported("menu"));
}
