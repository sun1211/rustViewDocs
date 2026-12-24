//! A file in the program of its type (README D9).

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

use super::links::SUCCESS_ABOVE;
use super::{Com, failed};
use crate::Result;

/// Opens a copy that `TempMediaPlayer` has named; its ending is always that of audio or video.
pub fn open_file(path: &Path) -> Result<()> {
    // A player can be registered as a COM object
    let _com = Com::new();
    let path: Vec<u16> = path.as_os_str().encode_wide().collect();
    let path = HSTRING::from_wide(&path);
    // SAFETY: the texts end with a zero and live until the call returns
    let result = unsafe { ShellExecuteW(None, w!("open"), &path, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    // Without a program for the type there is no player
    if result.0 as isize > SUCCESS_ABOVE { Ok(()) } else { Err(failed("media")) }
}
