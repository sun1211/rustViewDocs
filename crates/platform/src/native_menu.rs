//! The menu bar (`$SRC` `main/menu.ts`).

use crate::Result;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuItem {
    /// An entry that runs a command; the accelerator is written as in `$SRC` (`CmdOrCtrl+O`).
    Command {
        id: String,
        label: String,
        accelerator: Option<String>,
    },
    Separator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub label: String,
    pub items: Vec<MenuItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuModel {
    pub menus: Vec<Menu>,
}

/// Receives the command id of a clicked entry.
pub type MenuListener = Box<dyn Fn(String) + Send + Sync>;

pub trait NativeMenu: Send + Sync {
    /// Shows `menu` as the menu bar, replacing the one before. Without menus the window has no bar at all.
    fn install(&self, menu: &MenuModel, on_click: MenuListener) -> Result<()>;
}
