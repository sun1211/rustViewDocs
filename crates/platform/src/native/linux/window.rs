//! What the X server knows about the window of this app. Under Wayland nobody can be asked.

use x11rb::connection::Connection as _;
use x11rb::properties::WmSizeHints;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;

use super::is_wayland;

/// Entries of a list that are looked at; a screen has far fewer windows.
const MOST: u32 = 4096;

struct Screen {
    connection: RustConnection,
    root: Window,
}

impl Screen {
    fn new() -> Option<Self> {
        // XWayland would answer too, but it does not know this window
        if is_wayland() {
            return None;
        }
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        Some(Self { connection, root })
    }

    /// A property that holds numbers.
    fn numbers(&self, window: Window, name: &str, kind: AtomEnum) -> Option<Vec<u32>> {
        let name = self.connection.intern_atom(true, name.as_bytes()).ok()?.reply().ok()?.atom;
        let answer = self.connection.get_property(false, window, name, kind, 0, MOST).ok()?.reply().ok()?;
        // Another program can have written it in another form
        Some(answer.value32()?.collect())
    }

    /// The one in front can belong to another program.
    fn is_ours(&self, window: Window) -> bool {
        self.numbers(window, "_NET_WM_PID", AtomEnum::CARDINAL).is_some_and(|pid| pid == [std::process::id()])
    }
}

/// The window in front, when it is one of this app, as portals want it named.
pub(super) fn front() -> Option<String> {
    let screen = Screen::new()?;
    let window = *screen.numbers(screen.root, "_NET_ACTIVE_WINDOW", AtomEnum::WINDOW)?.first()?;
    screen.is_ours(window).then(|| format!("x11:{window:x}"))
}

/// The smallest size, without its frame, that the desktop lets the user drag the window of this app to; in device pixels.
#[must_use]
pub fn smallest_window() -> Option<[i32; 2]> {
    let screen = Screen::new()?;
    // The windows of all programs, as the window manager lists them
    let windows = screen.numbers(screen.root, "_NET_CLIENT_LIST", AtomEnum::WINDOW)?;
    let ours = windows.into_iter().find(|window| screen.is_ours(*window))?;
    let (width, height) = WmSizeHints::get_normal_hints(&screen.connection, ours).ok()?.reply().ok()??.min_size?;
    Some([width, height])
}
