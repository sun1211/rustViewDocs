//! Text on the clipboard (`$SRC` Electron `clipboard`).

use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{Result as WinResult, w};

use super::failed;
use crate::{Clipboard, Result};

/// Another program can hold the clipboard for a moment: this many looks, this far apart.
const TRIES: u32 = 10;
const PAUSE: Duration = Duration::from_millis(20);

#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsClipboard;

impl Clipboard for WindowsClipboard {
    fn write_text(&self, text: &str) -> Result<()> {
        write(text).map_err(|_| failed("clipboard"))
    }
}

fn write(text: &str) -> WinResult<()> {
    // The memory first: a failure must not leave the clipboard empty
    let memory = Memory::of(text)?;
    let owner = Owner::new()?;
    let _open = Opened::new(owner.0)?;
    // SAFETY: the clipboard is open, and belongs to `owner` once it is empty
    unsafe { EmptyClipboard()? };
    // SAFETY: the memory is movable and unlocked, as this format wants it
    unsafe { SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memory.0.0)))? };
    // It belongs to Windows now
    std::mem::forget(memory);
    Ok(())
}

/// Zero-terminated UTF-16 in memory that can be handed to the clipboard.
struct Memory(HGLOBAL);

impl Memory {
    fn of(text: &str) -> WinResult<Self> {
        let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
        // SAFETY: a plain allocation of the size of the text
        let memory = Self(unsafe { GlobalAlloc(GMEM_MOVEABLE, size_of_val(text.as_slice()))? });
        // SAFETY: the block is as long as `text`; the lock ends before anyone else sees the block
        unsafe {
            let target = GlobalLock(memory.0).cast::<u16>();
            if target.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(text.as_ptr(), target, text.len());
            // The last unlock reports "no error" as an error
            GlobalUnlock(memory.0).ok();
        }
        Ok(memory)
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: only memory that was not handed over is dropped
        unsafe { GlobalFree(Some(self.0)).ok() };
    }
}

/// A window that is never seen. Without an owner Windows may refuse the data.
struct Owner(HWND);

impl Owner {
    fn new() -> WinResult<Self> {
        // A class that is always there needs no registration
        let (class, no_style) = (w!("STATIC"), WINDOW_EX_STYLE::default());
        // Message-only: it is on no screen and in no task bar
        // SAFETY: a class of the system, and no pointer to anything of ours
        let window = unsafe {
            CreateWindowExW(
                no_style,
                class,
                None,
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )?
        };
        Ok(Self(window))
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: made by this thread, which is the one that drops it
        unsafe { DestroyWindow(self.0).ok() };
    }
}

/// The open clipboard; no other program can use it until this is dropped.
struct Opened;

impl Opened {
    fn new(owner: HWND) -> WinResult<Self> {
        let mut tries = 0;
        loop {
            tries += 1;
            // SAFETY: `owner` is a window of this thread
            match unsafe { OpenClipboard(Some(owner)) } {
                Ok(()) => return Ok(Self),
                // Held for longer than a moment: the caller tells the user
                Err(error) if tries >= TRIES => return Err(error),
                Err(_) => std::thread::sleep(PAUSE),
            }
        }
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: opened by this thread
        unsafe { CloseClipboard().ok() };
    }
}
