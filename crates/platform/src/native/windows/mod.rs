//! The services of Windows (ARCHITECTURE §7.4), over the Win32 calls themselves: L1 stays free of `muda`, `rfd` and
//! `arboard` (§5.2). All `unsafe` of these services is in this folder.
#![allow(unsafe_code)]

mod clipboard;
mod dialogs;
mod job;
mod links;
mod media;
mod menu;
mod power;
mod single_instance;
mod theme;

pub use clipboard::WindowsClipboard;
pub use dialogs::WindowsDialogs;
pub(super) use job::{Job, without_console};
pub use links::WindowsLinkLauncher;
pub use media::open_file;
pub use menu::{WindowsMenu, smallest_window};
pub use power::WindowsPower;
pub use single_instance::PipeSingleInstance;
pub use theme::WindowsTheme;

use vd_contracts::EngineError;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};

/// The error of a service. Windows' own text stays out: it can name a file.
fn failed(service: &str) -> EngineError {
    EngineError::Engine { message: format!("{service}: Windows refused") }
}

/// COM on this thread for as long as it lives; the shell needs it.
struct Com {
    is_ours: bool,
}

impl Com {
    fn new() -> Self {
        // SAFETY: no pointer is passed; a thread that has COM already only counts one more use
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Self { is_ours: result.is_ok() }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // A thread that uses COM in another way was not counted, so there is nothing to give back
        if self.is_ours {
            // SAFETY: balances the call of `new` on the same thread, as `Com` never leaves its function
            unsafe { CoUninitialize() };
        }
    }
}
