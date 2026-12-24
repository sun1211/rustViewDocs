//! Services without a window: theme, links, power, and one running app.

use std::process::Command;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use vd_contracts::{AppTheme, EngineError};
use vd_platform::native::{PipeSingleInstance, WindowsLinkLauncher, WindowsPower, WindowsTheme};
use vd_platform::{InstanceRole, LinkLauncher, Power, PowerEvent, SingleInstance, SystemTheme};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, HWND_MESSAGE, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, PostMessageW,
    WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::core::w;

use super::{WAIT, wait_for};
use crate::TempDir;

/// Long enough for something to arrive that should not.
const QUIET: Duration = Duration::from_millis(300);

#[test]
fn the_theme_is_the_one_of_the_settings_of_windows() {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    // The same number, read by the tool of Windows
    let output = Command::new("reg").args(["query", key, "/v", "AppsUseLightTheme"]).output().unwrap();
    let is_dark = String::from_utf8_lossy(&output.stdout).trim_end().ends_with("0x0");
    let expected = if is_dark { AppTheme::Dark } else { AppTheme::Light };
    assert_eq!(WindowsTheme.theme(), Ok(expected));
}

#[test]
fn only_web_and_mail_links_reach_windows() {
    // Each of these would start a program or open a file
    for url in
        ["notepad.exe", r"C:\Windows\win.ini", "file:///C:/Windows/win.ini", "javascript:alert(1)", " https://a", ""]
    {
        assert_eq!(WindowsLinkLauncher.open(url), Err(EngineError::Validation { field: "url".into() }), "{url}");
    }
}

/// The hidden window of the service in this process; the app of the user can be running with its own.
fn power_window() -> HWND {
    let mut window = HWND::default();
    loop {
        // SAFETY: looks at names only; the class is that of the service
        window = unsafe { FindWindowExW(Some(HWND_MESSAGE), Some(window), w!("ViewDocsPower"), None) }.unwrap();
        let mut process = 0;
        // SAFETY: `process` is writable
        unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
        if process == std::process::id() {
            return window;
        }
    }
}

#[test]
fn sleep_and_lock_are_told_and_their_ends_are_not() {
    let (send, events) = channel();
    WindowsPower.subscribe(Box::new(move |event| send.send(event).unwrap())).unwrap();
    let window = power_window();
    // The messages Windows sends, with the end of each state between them
    let messages = [
        (WM_POWERBROADCAST, PBT_APMSUSPEND),
        (WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC),
        (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK),
        (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK),
    ];
    for (message, detail) in messages {
        // SAFETY: a message without pointers to a window of this process
        unsafe { PostMessageW(Some(window), message, WPARAM(detail as usize), LPARAM(0)).unwrap() };
    }
    assert_eq!(events.recv_timeout(WAIT), Ok(PowerEvent::Suspend));
    assert_eq!(events.recv_timeout(WAIT), Ok(PowerEvent::LockScreen));
    assert!(events.recv_timeout(QUIET).is_err());
}

/// What Windows itself says, in milliseconds.
fn idle_ms() -> u32 {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `info` is writable and carries its own size
    unsafe {
        assert!(GetLastInputInfo(&raw mut info).as_bool());
        GetTickCount().wrapping_sub(info.dwTime)
    }
}

#[test]
fn idle_time_is_that_of_windows_in_seconds() {
    // Someone may be using the computer: wait for the first pause of two seconds
    wait_for("pause of the user", || (idle_ms() >= 2000).then_some(()));
    let (before, seconds, after) = (idle_ms(), WindowsPower.idle_seconds().unwrap(), idle_ms());
    // A key pressed between the looks starts the count again
    let is_between = (u64::from(before) / 1000..=u64::from(after) / 1000).contains(&seconds);
    assert!(is_between || after < before, "{before} ms, {seconds} s, {after} ms");
}

/// The first launch with a data folder, and what later ones hand to it.
fn first(instance: &PipeSingleInstance) -> Receiver<Vec<String>> {
    let (send, received) = channel();
    // Its own file must not show up among those it hears of
    let role = instance.acquire(&["own.pdf".into()], Box::new(move |args| send.send(args).unwrap()));
    assert_eq!(role, Ok(InstanceRole::Primary));
    received
}

fn is_secondary(instance: &PipeSingleInstance, args: &[String]) {
    let role = instance.acquire(args, Box::new(|_| panic!("a later launch receives nothing")));
    assert_eq!(role, Ok(InstanceRole::Secondary));
}

#[test]
fn a_later_launch_hands_its_arguments_to_the_first() {
    let dir = TempDir::new();
    let instance = PipeSingleInstance::new(dir.path());
    let received = first(&instance);
    // Any letter, a quote and a line break arrive as they were; a launch without files arrives too
    let args = vec![r"C:\Büro\年度 “x”.docx".to_owned(), "a\n\"b\"".to_owned()];
    is_secondary(&instance, &args);
    is_secondary(&instance, &[]);
    assert_eq!(received.recv_timeout(WAIT), Ok(args));
    assert_eq!(received.recv_timeout(WAIT), Ok(Vec::new()));
    // Its own arguments never come back to it
    assert!(received.recv_timeout(QUIET).is_err());
}

#[test]
fn the_same_folder_in_other_letters_is_the_same_app_and_another_folder_is_not() {
    let (dir, other) = (TempDir::new(), TempDir::new());
    let received = first(&PipeSingleInstance::new(dir.path()));
    // Windows takes both spellings for one folder
    let shouted = dir.path().to_string_lossy().to_uppercase();
    is_secondary(&PipeSingleInstance::new(shouted.as_ref()), &["x".into()]);
    assert_eq!(received.recv_timeout(WAIT), Ok(vec!["x".to_owned()]));
    first(&PipeSingleInstance::new(other.path()));
}

#[test]
fn many_launches_at_once_are_all_heard_and_none_becomes_a_second_app() {
    let dir = TempDir::new();
    let received = first(&PipeSingleInstance::new(dir.path()));
    std::thread::scope(|scope| {
        // Selecting many files in Explorer and pressing Enter starts one launch for each
        for index in 0..40 {
            let path = dir.path();
            scope.spawn(move || is_secondary(&PipeSingleInstance::new(path), &[index.to_string()]));
        }
    });
    // Any order, but each exactly once
    let mut heard: Vec<u32> = (0..40).map(|_| received.recv_timeout(WAIT).unwrap()[0].parse().unwrap()).collect();
    heard.sort_unstable();
    assert_eq!(heard, (0..40).collect::<Vec<_>>());
}

#[test]
fn a_launch_with_as_many_files_as_windows_allows_is_heard() {
    let dir = TempDir::new();
    let instance = PipeSingleInstance::new(dir.path());
    let received = first(&instance);
    // The longest command line has 32,767 characters
    let args = vec!["\u{5e74}".repeat(100); 327];
    is_secondary(&instance, &args);
    assert_eq!(received.recv_timeout(WAIT), Ok(args));
}

#[test]
fn a_launch_that_the_first_app_never_hears_gives_up() {
    let dir = TempDir::new();
    let instance = PipeSingleInstance::new(dir.path());
    // The first app hangs with the first launch it hears
    let (hangs, is_hanging) = channel();
    let (end, wait) = channel::<()>();
    let wait = Mutex::new(wait);
    let listener = move |_| {
        hangs.send(()).ok();
        wait.lock().unwrap().recv().ok();
    };
    assert_eq!(instance.acquire(&[], Box::new(listener)), Ok(InstanceRole::Primary));
    is_secondary(&instance, &[]);
    is_hanging.recv_timeout(WAIT).unwrap();
    // The one end that is still free takes one more; after that there is none
    is_secondary(&instance, &[]);
    // In a thread, so that one that waits for ever fails this test instead of stopping it
    let (answer, answered) = channel();
    std::thread::spawn(move || answer.send(instance.acquire(&[], Box::new(|_| {}))));
    assert!(answered.recv_timeout(WAIT).unwrap().is_err());
    drop(end);
}
