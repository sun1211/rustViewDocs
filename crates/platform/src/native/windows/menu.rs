//! The menu bar in the window (`$SRC` `main/menu.ts`).

use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateMenu, CreatePopupMenu, DestroyMenu, EnumThreadWindows, GWL_EXSTYLE, GWL_STYLE, GetMenu,
    GetWindowLongW, HMENU, MF_POPUP, MF_SEPARATOR, MF_STRING, MINMAXINFO, SendMessageW, SetMenu, WM_COMMAND,
    WM_GETMINMAXINFO, WM_NCDESTROY, WS_CAPTION, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, HSTRING, PCWSTR, Result as WinResult};

use super::failed;
use crate::{Menu, MenuItem, MenuListener, MenuModel, NativeMenu, Result};

/// Names our procedure among those of the window.
const SUBCLASS: usize = 1;

/// What a click needs.
struct Installed {
    /// Without its title bar, as in full screen, it could not be found again.
    window: HWND,
    /// The command of the entry with the number `index + 1`; Windows keeps 0 for "nothing was chosen".
    commands: Vec<String>,
    listener: MenuListener,
}

thread_local! {
    /// The menu of the window of this thread. Windows calls back on the thread that made the window.
    static INSTALLED: RefCell<Option<Rc<Installed>>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsMenu;

impl NativeMenu for WindowsMenu {
    /// Called on the thread of the window, once the window is there.
    fn install(&self, menu: &MenuModel, on_click: MenuListener) -> Result<()> {
        let known = INSTALLED.with_borrow(|installed| installed.as_ref().map(|installed| installed.window));
        let window = known.or_else(main_window).ok_or_else(|| failed("menu"))?;
        let mut commands = Vec::new();
        let bar = Bar::of(menu, &mut commands).map_err(|_| failed("menu"))?;
        // The clicks of the new menu only come after this call, on this same thread
        INSTALLED.set(Some(Rc::new(Installed { window, commands, listener: on_click })));
        // SAFETY: the window belongs to this thread; asking again for the same procedure changes nothing
        let is_watched = unsafe { SetWindowSubclass(window, Some(window_proc), SUBCLASS, 0) }.as_bool();
        if !is_watched {
            return Err(failed("menu"));
        }
        // SAFETY: reads the menu of a window that is open
        let before = unsafe { GetMenu(window) };
        // An empty bar would still take a line of the window
        let shown = (!menu.menus.is_empty()).then_some(bar.0);
        // SAFETY: the menu is complete and no other window has it
        unsafe { SetMenu(window, shown) }.map_err(|_| failed("menu"))?;
        // It belongs to the window now, which frees it; the one before belongs to nobody
        if shown.is_some() {
            std::mem::forget(bar);
        }
        if !before.is_invalid() {
            // SAFETY: no window shows it any more
            unsafe { DestroyMenu(before).ok() };
        }
        Ok(())
    }
}

/// A menu that no window has yet. Its popups are freed with it.
struct Bar(HMENU);

impl Bar {
    fn of(model: &MenuModel, commands: &mut Vec<String>) -> WinResult<Self> {
        // SAFETY: a new, empty menu
        let bar = Self(unsafe { CreateMenu()? });
        for menu in &model.menus {
            let popup = popup(menu, commands)?;
            let label = HSTRING::from(literal(&menu.label));
            // SAFETY: with this flag the number is the menu to hang in, which the bar owns from now on
            unsafe { AppendMenuW(bar.0, MF_POPUP, popup.0.0 as usize, &label)? };
            std::mem::forget(popup);
        }
        Ok(bar)
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        // SAFETY: only a menu that was not handed over is dropped
        unsafe { DestroyMenu(self.0).ok() };
    }
}

fn popup(menu: &Menu, commands: &mut Vec<String>) -> WinResult<Bar> {
    // SAFETY: a new, empty menu
    let popup = Bar(unsafe { CreatePopupMenu()? });
    for item in &menu.items {
        match item {
            // SAFETY: a line has neither a number nor a text
            MenuItem::Separator => unsafe { AppendMenuW(popup.0, MF_SEPARATOR, 0, PCWSTR::null())? },
            MenuItem::Command { id, label, accelerator } => {
                commands.push(id.clone());
                let text = HSTRING::from(text_of(label, accelerator.as_deref()));
                // SAFETY: Windows copies the text
                unsafe { AppendMenuW(popup.0, MF_STRING, commands.len(), &text)? };
            }
        }
    }
    Ok(popup)
}

/// A `&` in a label would underline the letter after it.
fn literal(label: &str) -> String {
    label.replace('&', "&&")
}

/// What stands after the tab is shown at the right edge. The shell listens to the keys, not this menu.
fn text_of(label: &str, accelerator: Option<&str>) -> String {
    let label = literal(label);
    // The model names keys as Electron does
    match accelerator {
        Some(keys) => format!("{label}\t{}", keys.replace("CmdOrCtrl", "Ctrl")),
        None => label,
    }
}

/// The window of the app: of this thread, with a title bar, and not one of the hidden helpers of the event loop.
fn main_window() -> Option<HWND> {
    let mut found = HWND::default();
    // SAFETY: the callback writes to `found`, which outlives the call
    unsafe {
        let target = LPARAM((&raw mut found) as isize);
        // The answer only says whether the callback stopped early
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(look_at), target);
    }
    (!found.is_invalid()).then_some(found)
}

/// The smallest size, with its frame, that Windows lets the user drag the window of this thread to; in device pixels.
#[must_use]
pub fn smallest_window() -> Option<[i32; 2]> {
    let window = main_window()?;
    let mut limits = MINMAXINFO::default();
    let target = LPARAM((&raw mut limits) as isize);
    // SAFETY: this message is answered by writing into `limits`, before the call returns
    unsafe { SendMessageW(window, WM_GETMINMAXINFO, None, Some(target)) };
    Some([limits.ptMinTrackSize.x, limits.ptMinTrackSize.y])
}

unsafe extern "system" fn look_at(window: HWND, target: LPARAM) -> BOOL {
    // SAFETY: the window exists while Windows lists it
    let (style, extended) = unsafe { (GetWindowLongW(window, GWL_STYLE), GetWindowLongW(window, GWL_EXSTYLE)) };
    let has_title = style.cast_unsigned() & WS_CAPTION.0 == WS_CAPTION.0;
    let is_helper = extended.cast_unsigned() & WS_EX_TOOLWINDOW.0 != 0;
    if !has_title || is_helper {
        return true.into();
    }
    // SAFETY: `main_window` passed the address of its own variable and waits for this
    unsafe { *(target.0 as *mut HWND) = window };
    // One is enough
    false.into()
}

/// The command of a click. The upper half of `detail` is 0 for a menu, and the number is that of the entry.
fn command_at(installed: &Installed, detail: usize) -> Option<&String> {
    installed.commands.get(detail.checked_sub(1)?)
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // A click of a menu names no window
    if message == WM_COMMAND && lparam.0 == 0 {
        // Taken out of the cell first: the listener may install another menu
        let installed = INSTALLED.with_borrow(Clone::clone);
        if let Some(installed) = installed
            && let Some(command) = command_at(&installed, wparam.0)
        {
            (installed.listener)(command.clone());
            return LRESULT(0);
        }
    }
    if message == WM_NCDESTROY {
        INSTALLED.set(None);
        // SAFETY: the procedure that was set in `install`; it must be gone before the window is
        unsafe {
            let _ = RemoveWindowSubclass(window, Some(window_proc), SUBCLASS);
        }
    }
    // SAFETY: what Windows passed is passed on
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}
