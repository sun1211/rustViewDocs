//! L4: window, menus, shortcuts, modals. For now one window: it runs the commands, draws the state and sleeps.
//! What the window shows is a [`Root`], which the composition root builds from the screens of the features.

mod frame_loop;
mod window;

pub use frame_loop::{Root, Shell, ShellParts, waker};
pub use window::window_options;
