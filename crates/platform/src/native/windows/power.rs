//! Suspend, lock and idle time (`$SRC` `main/main.ts` `watchPower`).

use std::cell::RefCell;
use std::sync::mpsc::{Sender, channel};

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Power::RegisterSuspendResumeNotification;
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
    PBT_APMSUSPEND, RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WNDCLASSW,
    WTS_SESSION_LOCK,
};
use windows::core::{PCWSTR, Result as WinResult, w};

use super::failed;
use crate::{Power, PowerEvent, PowerListener, Result};

/// The class of the window that receives the events.
const CLASS: PCWSTR = w!("ViewDocsPower");

thread_local! {
    /// The listener of the window of this thread.
    static LISTENER: RefCell<Option<PowerListener>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsPower;

impl Power for WindowsPower {
    fn subscribe(&self, listener: PowerListener) -> Result<()> {
        let (ready, answer) = channel();
        // Windows sends the events to a window, and only the thread that made it receives them. The thread ends
        // with the app: it sleeps until a message comes
        std::thread::Builder::new()
            .name("power".into())
            .spawn(move || listen(listener, &ready))
            .map_err(|_| failed("power"))?;
        // A thread that is gone without an answer failed too
        answer.recv().unwrap_or(Err(windows::core::Error::empty())).map_err(|_| failed("power"))
    }

    fn idle_seconds(&self) -> Result<u64> {
        let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // SAFETY: `info` is writable and carries its own size
        if !unsafe { GetLastInputInfo(&raw mut info) }.as_bool() {
            return Err(failed("power"));
        }
        // Both clocks start again every 49.7 days; the difference stays right
        // SAFETY: takes nothing
        let idle = unsafe { GetTickCount() }.wrapping_sub(info.dwTime);
        Ok(u64::from(idle) / 1000)
    }
}

/// Makes the window, says whether that worked, and then passes on what it receives.
fn listen(listener: PowerListener, ready: &Sender<WinResult<()>>) {
    LISTENER.set(Some(listener));
    let window = open_window();
    let is_open = window.is_ok();
    ready.send(window.map(|_| ())).ok();
    let mut message = MSG::default();
    // Zero is the end and a negative number an error: both stop the loop
    // SAFETY: `message` is writable, and every message belongs to the window of this thread
    while is_open && unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
        // SAFETY: the message that was just received
        unsafe { DispatchMessageW(&raw const message) };
    }
}

fn open_window() -> WinResult<HWND> {
    let class = WNDCLASSW { lpfnWndProc: Some(window_proc), lpszClassName: CLASS, ..Default::default() };
    // SAFETY: the name and the procedure live as long as the program; a second registration changes nothing
    unsafe { RegisterClassW(&raw const class) };
    let (style, no_style) = (WINDOW_STYLE::default(), WINDOW_EX_STYLE::default());
    // SAFETY: the class is registered, and no pointer is passed
    let window =
        unsafe { CreateWindowExW(no_style, CLASS, None, style, 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)? };
    // SAFETY: the window is open and stays so until this thread ends
    unsafe {
        // Asked for by name, or a computer with modern standby would not tell
        RegisterSuspendResumeNotification(HANDLE(window.0), DEVICE_NOTIFY_WINDOW_HANDLE)?;
        // Without the service for sessions there is still suspend
        WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION).ok();
    }
    Ok(window)
}

/// What a message means for the app.
fn event_of(message: u32, detail: usize) -> Option<PowerEvent> {
    // Waking up and unlocking release nothing, so they are not told
    match (message, u32::try_from(detail)) {
        (WM_POWERBROADCAST, Ok(PBT_APMSUSPEND)) => Some(PowerEvent::Suspend),
        (WM_WTSSESSION_CHANGE, Ok(WTS_SESSION_LOCK)) => Some(PowerEvent::LockScreen),
        _ => None,
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(event) = event_of(message, wparam.0) {
        LISTENER.with_borrow(|listener| listener.iter().for_each(|listener| listener(event)));
    }
    // SAFETY: what Windows passed is passed on
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
