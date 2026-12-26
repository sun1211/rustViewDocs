//! The services of Linux (ARCHITECTURE §7.4): X11 and D-Bus themselves, as L1 stays free of `muda`, `rfd` and `arboard`
//! (§5.2). The menu bar is drawn by the shell: Linux has none of its own. All `unsafe` of these services is in this folder.
#![allow(unsafe_code)]

mod child;
mod clipboard;
mod dialogs;
mod links;
mod power;
mod single_instance;
mod theme;
mod window;

use std::time::Duration;

pub(super) use child::spawn_bound;
pub use clipboard::LinuxClipboard;
pub use dialogs::PortalDialogs;
pub use links::{XdgLinkLauncher, open_file};
pub use power::LogindPower;
pub use single_instance::SocketSingleInstance;
pub use theme::PortalTheme;
use vd_contracts::EngineError;
pub use window::smallest_window;
use zbus::blocking::{Connection, connection::Builder};

/// The desktop portal: the one place where every desktop has its settings and its dialogs.
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
/// A service that is broken must not keep the app waiting: the first start asks for the theme.
const PATIENCE: Duration = Duration::from_secs(2);

/// The error of a service. The system's own text stays out: it can name a file.
fn failed(service: &str) -> EngineError {
    EngineError::Engine { message: format!("{service}: Linux refused") }
}

/// A connection whose calls end after `patience`.
fn connected(bus: zbus::Result<Builder<'static>>, patience: Duration) -> zbus::Result<Connection> {
    bus?.method_timeout(patience).build()
}

/// Whether the window is one of Wayland, where X11 knows neither the input nor the window in front.
fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
}
