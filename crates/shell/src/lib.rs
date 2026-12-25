//! L4: window, menus, shortcuts, modals. One window: it runs the commands, draws the state and sleeps.
//! What the window shows is a [`Root`], which the composition root builds from the screens of the features.

mod frame_loop;
mod keys;
mod menu;
mod modals;
mod window;

pub use frame_loop::{Root, Shell, ShellParts, toggle_full_screen, waker};
pub use window::{Graphics, window_options};
