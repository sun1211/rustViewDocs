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
        todo!()
    }

    /// Clicks the entry `id` of the current menu; an id the menu does not have does nothing.
    pub fn click(&self, id: &str) {
        todo!()
    }
}

impl NativeMenu for FakeNativeMenu {
    fn install(&self, menu: &MenuModel, on_click: MenuListener) -> Result<()> {
        todo!()
    }
}
