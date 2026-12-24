//! The open-file dialog (`$SRC` `main/file-gateway.ts` `pickFiles`).

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::Foundation::ERROR_CANCELLED;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::core::{HSTRING, PCWSTR, Result as WinResult, w};

use super::{Com, failed};
use crate::{Dialogs, PickRequest, Result};

#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsDialogs;

impl Dialogs for WindowsDialogs {
    fn pick_files(&self, request: &PickRequest) -> Result<Option<Vec<PathBuf>>> {
        let _com = Com::new();
        // The user who closes the dialog is no error
        match pick(request) {
            Ok(paths) => Ok(Some(paths)),
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
            Err(_) => Err(failed("dialogs")),
        }
    }
}

/// `["docx", "pdf"]` → `*.docx;*.pdf`.
fn pattern(extensions: &[String]) -> String {
    extensions.iter().map(|extension| format!("*.{extension}")).collect::<Vec<_>>().join(";")
}

fn pick(request: &PickRequest) -> WinResult<Vec<PathBuf>> {
    // SAFETY: COM is there for the whole call, and every text lives until `Show` has returned
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        // One filter; "All files" is deliberately absent, as in `$SRC`
        let pattern = HSTRING::from(pattern(&request.extensions));
        let filter = COMDLG_FILTERSPEC { pszName: w!("Documents"), pszSpec: PCWSTR(pattern.as_ptr()) };
        dialog.SetFileTypes(&[filter])?;
        // Only files with a path can be read
        let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST;
        if request.multiple {
            options |= FOS_ALLOWMULTISELECT;
        }
        dialog.SetOptions(options)?;
        // On top of the window that asked, which waits until the dialog is closed
        let window = GetActiveWindow();
        dialog.Show(if window.is_invalid() { None } else { Some(window) })?;
        let items = dialog.GetResults()?;
        (0..items.GetCount()?)
            .map(|index| {
                let name = items.GetItemAt(index)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = OsString::from_wide(name.as_wide());
                // The text is ours to free
                CoTaskMemFree(Some(name.0.cast()));
                Ok(PathBuf::from(path))
            })
            .collect()
    }
}
