//! A menu a test can read and click.

use std::sync::{Arc, Mutex};

use super::lock;
use crate::{MenuItem, MenuListener, MenuModel, NativeMenu, Result};

#[derive(Default)]
pub struct FakeNativeMenu {
    installed: Mutex<Vec<MenuModel>>,
    listener: Mutex<Option<Arc<MenuListener>>>,
}

impl FakeNativeMenu {
    /// Every menu installed, oldest first.
    pub fn installed(&self) -> Vec<MenuModel> {
        lock(&self.installed).clone()
    }

    /// Clicks the entry `id` of the current menu; an id the menu does not have does nothing.
    pub fn click(&self, id: &str) {
        let has_entry = lock(&self.installed).last().is_some_and(|menu| {
            let mut items = menu.menus.iter().flat_map(|m| &m.items);
            items.any(|item| matches!(item, MenuItem::Command { id: have, .. } if have == id))
        });
        // Called outside the lock, so a click may install another menu
        let listener = lock(&self.listener).clone();
        // Only an entry of the menu reaches the listener
        if let Some(listener) = listener.filter(|_| has_entry) {
            listener(id.to_owned());
        }
    }
}

impl NativeMenu for FakeNativeMenu {
    fn install(&self, menu: &MenuModel, on_click: MenuListener) -> Result<()> {
        lock(&self.installed).push(menu.clone());
        *lock(&self.listener) = Some(Arc::new(on_click));
        Ok(())
    }
}
