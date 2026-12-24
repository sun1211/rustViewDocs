//! The default browser (`$SRC` `shell.openExternal`).

use vd_contracts::EngineError;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

use super::{Com, failed};
use crate::{LinkLauncher, Result};

/// The only starts of a link that are opened. Why again after core's policy: this call would start any program.
const SCHEMES: [&str; 3] = ["http://", "https://", "mailto:"];
/// `ShellExecuteW` answers with a number above this when it worked.
pub(super) const SUCCESS_ABOVE: isize = 32;

#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsLinkLauncher;

impl LinkLauncher for WindowsLinkLauncher {
    fn open(&self, url: &str) -> Result<()> {
        let start = url.to_ascii_lowercase();
        if !SCHEMES.iter().any(|scheme| start.starts_with(scheme)) {
            return Err(EngineError::Validation { field: "url".into() });
        }
        // A browser can be registered as a COM object
        let _com = Com::new();
        let url = HSTRING::from(url);
        // SAFETY: the texts end with a zero and live until the call returns
        let result = unsafe { ShellExecuteW(None, w!("open"), &url, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        if result.0 as isize > SUCCESS_ABOVE { Ok(()) } else { Err(failed("links")) }
    }
}
