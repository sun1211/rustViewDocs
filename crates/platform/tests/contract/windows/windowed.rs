//! The menu bar, the clipboard and the file dialog. The window of the menu is never shown; the other two run on a desktop
//! and a clipboard of their own, apart from those of the user (nextest runs each test in a process of its own).

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use vd_contracts::EngineError;
use vd_platform::native::{WindowsClipboard, WindowsDialogs, WindowsMenu};
use vd_platform::{Clipboard, Dialogs, Menu, MenuItem, MenuModel, NativeMenu, PickRequest};
use windows::Win32::Foundation::{GENERIC_ALL, HGLOBAL, HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::StationsAndDesktops::{
    CreateDesktopW, CreateWindowStationW, DESKTOP_CONTROL_FLAGS, HDESK, SetProcessWindowStation, SetThreadDesktop,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, FindWindowExW, GWL_STYLE, GetMenu, GetMenuItemCount, GetMenuItemID, GetMenuStringW,
    GetSubMenu, GetWindowTextLengthW, HMENU, IDCANCEL, IDOK, IsWindowVisible, MF_BYPOSITION, PostMessageW,
    SendMessageW, SetWindowLongW, SetWindowTextW, WINDOW_EX_STYLE, WM_COMMAND, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW,
    WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::{WAIT, wait_for};
use crate::TempDir;

/// A window that is never shown.
fn window(extended: WINDOW_EX_STYLE) -> HWND {
    // SAFETY: a class of the system, and no pointer to anything of ours
    unsafe {
        let class = w!("STATIC");
        CreateWindowExW(extended, class, None, WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, None, None, None, None).unwrap()
    }
}

fn command(id: &str, label: &str, accelerator: Option<&str>) -> MenuItem {
    MenuItem::Command { id: id.into(), label: label.into(), accelerator: accelerator.map(Into::into) }
}

/// The File and Help menus of a small app.
fn model() -> MenuModel {
    // With a key, a line, and an entry without a key
    let file = vec![
        command("documents.open", "Open…", Some("CmdOrCtrl+O")),
        MenuItem::Separator,
        command("app.quit", "Quit", None),
    ];
    // A label with the sign that Windows takes for an underline
    let help = vec![command("help", "Tips & Tricks", Some("F1"))];
    MenuModel { menus: vec![Menu { label: "File".into(), items: file }, Menu { label: "Help".into(), items: help }] }
}

/// The texts of a menu, a line being empty.
fn texts(menu: HMENU) -> Vec<String> {
    // SAFETY: reads a menu that a window has; the buffer is as long as the function is told
    unsafe {
        (0..GetMenuItemCount(Some(menu)))
            .map(|index| {
                // Longer than any label of these tests
                let mut text = [0; 100];
                let length = GetMenuStringW(menu, u32::try_from(index).unwrap(), Some(&mut text), MF_BYPOSITION);
                String::from_utf16(&text[..usize::try_from(length).unwrap()]).unwrap()
            })
            .collect()
    }
}

/// A click on the entry `item` of the menu `menu`, as Windows tells it.
fn click(window: HWND, menu: i32, item: i32) {
    // SAFETY: a window and a menu of this thread
    unsafe {
        let id = GetMenuItemID(GetSubMenu(GetMenu(window), menu), item);
        SendMessageW(window, WM_COMMAND, Some(WPARAM(id as usize)), Some(LPARAM(0)));
    }
}

#[test]
fn the_menu_bar_shows_the_model_and_sends_the_command_of_a_click() {
    // A hidden helper of the event loop is no window for a menu
    let helper = window(WS_EX_TOOLWINDOW);
    let refused = WindowsMenu.install(&model(), Box::new(|_| {}));
    assert!(matches!(refused, Err(EngineError::Engine { .. })), "{refused:?}");
    let window = window(WINDOW_EX_STYLE::default());
    let (send, clicks) = channel();
    WindowsMenu.install(&model(), Box::new(move |id| send.send(id).unwrap())).unwrap();
    // SAFETY: both windows belong to this thread
    let bar = unsafe {
        assert!(GetMenu(helper).is_invalid());
        GetMenu(window)
    };
    assert_eq!(texts(bar), ["File", "Help"]);
    // SAFETY: the bar has these two menus
    let (file, help) = unsafe { (GetSubMenu(bar, 0), GetSubMenu(bar, 1)) };
    assert_eq!(texts(file), ["Open…\tCtrl+O", "", "Quit"]);
    // One `&` would underline the space after it
    assert_eq!(texts(help), ["Tips && Tricks\tF1"]);
    click(window, 0, 2);
    click(window, 1, 0);
    click(window, 0, 0);
    // A number that no entry has, and a button that has the number of one
    // SAFETY: messages without pointers
    unsafe {
        SendMessageW(window, WM_COMMAND, Some(WPARAM(99)), Some(LPARAM(0)));
        SendMessageW(window, WM_COMMAND, Some(WPARAM(1)), Some(LPARAM(window.0 as isize)));
    }
    assert_eq!(clicks.try_iter().collect::<Vec<_>>(), ["app.quit", "help", "documents.open"]);
}

#[test]
fn a_new_menu_takes_the_place_of_the_one_before() {
    let window = window(WINDOW_EX_STYLE::default());
    let (send, clicks) = channel();
    WindowsMenu.install(&model(), Box::new(|_| panic!("the first menu is gone"))).unwrap();
    // Another language, for example
    let menu = Menu { label: "Datei".into(), items: vec![command("app.quit", "Beenden", None)] };
    WindowsMenu.install(&MenuModel { menus: vec![menu] }, Box::new(move |id| send.send(id).unwrap())).unwrap();
    // SAFETY: a window of this thread
    assert_eq!(texts(unsafe { GetMenu(window) }), ["Datei"]);
    click(window, 0, 0);
    assert_eq!(clicks.try_recv().as_deref(), Ok("app.quit"));
    // A closed window lets go of its listener
    // SAFETY: not used after this
    unsafe { DestroyWindow(window).unwrap() };
    assert_eq!(clicks.recv_timeout(WAIT), Err(RecvTimeoutError::Disconnected));
}

#[test]
fn a_menu_without_entries_takes_the_bar_away_also_from_a_window_without_a_title() {
    let window = window(WINDOW_EX_STYLE::default());
    let (send, clicks) = channel();
    WindowsMenu.install(&model(), Box::new(|_| {})).unwrap();
    // Full screen takes the title bar away, by which the window was found
    // SAFETY: a window of this thread
    unsafe { SetWindowLongW(window, GWL_STYLE, WS_POPUP.0.cast_signed()) };
    WindowsMenu.install(&MenuModel { menus: Vec::new() }, Box::new(|_| {})).unwrap();
    // SAFETY: as above
    assert!(unsafe { GetMenu(window) }.is_invalid());
    // And back again
    WindowsMenu.install(&model(), Box::new(move |id| send.send(id).unwrap())).unwrap();
    click(window, 0, 0);
    assert_eq!(clicks.try_recv().as_deref(), Ok("documents.open"));
}

/// The open clipboard of the test; closed again when the test ends, also by a panic.
struct Held(HWND);

impl Held {
    fn new() -> Option<Self> {
        let owner = window(WINDOW_EX_STYLE::default());
        // SAFETY: a window of this thread
        unsafe { OpenClipboard(Some(owner)) }.is_ok().then_some(Self(owner))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: opened by this thread, for this window
        unsafe {
            CloseClipboard().ok();
            DestroyWindow(self.0).ok();
        }
    }
}

/// Moves this process to the window station without a screen, which has a clipboard apart from that of the user. All programs
/// of a login share it, so the answer keeps it to one test at a time. `None` when that clipboard cannot be opened even
/// before the test starts: then the test proves nothing, and says so.
fn own_clipboard() -> Option<File> {
    let turn = File::create(Path::new(env!("CARGO_TARGET_TMPDIR")).join("clipboard.lock")).unwrap();
    turn.lock().unwrap();
    // SAFETY: no name and no attributes; the station stays until the process ends
    unsafe {
        let station = CreateWindowStationW(PCWSTR::null(), 0, GENERIC_ALL.0, None).unwrap();
        SetProcessWindowStation(station).unwrap();
    }
    enter(own_desktop());
    // A look before the test, so a failure later is one of our code
    if Held::new().is_none() {
        println!("SKIPPED, nothing was checked: the clipboard without a screen is already open");
        return None;
    }
    Some(turn)
}

fn own_desktop() -> HDESK {
    let name = HSTRING::from(format!("viewdocs-test-{}", std::process::id()));
    // SAFETY: the name is the only pointer
    unsafe { CreateDesktopW(&name, None, None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL.0, None).unwrap() }
}

/// Windows of this thread are on `desktop` from now on; it must not have one yet.
fn enter(desktop: HDESK) {
    // SAFETY: the desktop is open until the process ends
    unsafe { SetThreadDesktop(desktop).unwrap() };
}

fn clipboard_text() -> String {
    let _open = Held::new().unwrap();
    // SAFETY: the text belongs to the clipboard, which stays open while it is copied
    unsafe {
        // Up to the zero that ends it
        let memory = HGLOBAL(GetClipboardData(u32::from(CF_UNICODETEXT.0)).unwrap().0);
        let text = PWSTR(GlobalLock(memory).cast()).to_string().unwrap();
        GlobalUnlock(memory).ok();
        text
    }
}

#[test]
fn the_clipboard_holds_the_last_text_written() {
    let Some(_turn) = own_clipboard() else { return };
    // Line breaks, other scripts, a pair of surrogates, and nothing at all
    for text in ["first", "Zeile 1\r\nZeile 2\t年度 😀", ""] {
        WindowsClipboard.write_text(text).unwrap();
        assert_eq!(clipboard_text(), text);
    }
}

/// Opens the clipboard in another thread, as another program does, until something is sent or the sender is gone.
fn held_clipboard() -> (Sender<()>, JoinHandle<()>) {
    let (send, is_held) = channel();
    let (done, wait) = channel::<()>();
    let desktop = own_desktop().0 as usize;
    // A window belongs to a thread, so another thread is another holder
    let other = std::thread::spawn(move || {
        enter(HDESK(desktop as *mut _));
        let _held = Held::new().unwrap();
        send.send(()).unwrap();
        wait.recv().ok();
    });
    // Only now is the clipboard surely taken
    is_held.recv().unwrap();
    (done, other)
}

#[test]
fn a_clipboard_that_another_program_holds_is_an_error_and_not_a_hang() {
    let Some(_turn) = own_clipboard() else { return };
    WindowsClipboard.write_text("before").unwrap();
    let (done, other) = held_clipboard();
    // Held for the whole call
    assert!(matches!(WindowsClipboard.write_text("after"), Err(EngineError::Engine { .. })));
    // Free again: the text of before is still there, and the next one arrives
    done.send(()).unwrap();
    other.join().unwrap();
    assert_eq!(clipboard_text(), "before");
    WindowsClipboard.write_text("later").unwrap();
    assert_eq!(clipboard_text(), "later");
}

#[test]
fn a_clipboard_that_is_held_for_a_moment_is_waited_for() {
    let Some(_turn) = own_clipboard() else { return };
    let (done, other) = held_clipboard();
    // Clipboard managers look at every new text; the delay is that of such a look
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(60));
        done.send(()).unwrap();
    });
    // Starts while it is held, and ends after that
    WindowsClipboard.write_text("patient").unwrap();
    release.join().unwrap();
    other.join().unwrap();
    assert_eq!(clipboard_text(), "patient");
}

/// The open dialog of this process, once it can be used.
fn dialog() -> HWND {
    wait_for("dialog", || {
        // SAFETY: looks at the windows of the desktop of this thread, which only this test has
        let found = unsafe { FindWindowExW(None, None, w!("#32770"), None) }.ok()?;
        // SAFETY: only reads
        unsafe { IsWindowVisible(found) }.as_bool().then_some(found)
    })
}

/// The first window of a class inside `parent`, however deep.
fn inside(parent: HWND, classes: &[PCWSTR]) -> Option<HWND> {
    // SAFETY: only looks
    classes.iter().try_fold(parent, |parent, class| unsafe { FindWindowExW(Some(parent), None, *class, None) }.ok())
}

/// Runs the dialog on a desktop of its own while `act` uses it as a user would.
fn picked(multiple: bool, act: impl FnOnce(HWND)) -> Option<Vec<PathBuf>> {
    let desktop = own_desktop();
    let address = desktop.0 as usize;
    enter(desktop);
    let (send, answer) = channel();
    // The call blocks until the dialog is closed
    std::thread::spawn(move || {
        enter(HDESK(address as *mut _));
        let request = PickRequest { extensions: vec!["docx".into(), "pdf".into()], multiple };
        send.send(WindowsDialogs.pick_files(&request)).ok();
    });
    act(dialog());
    // A dialog that stays open fails the test, and ends with its process
    answer.recv_timeout(WAIT).unwrap().unwrap()
}

fn press(dialog: HWND, button: i32) {
    // SAFETY: a message without pointers
    unsafe { PostMessageW(Some(dialog), WM_COMMAND, WPARAM(button as usize), LPARAM(0)).unwrap() };
}

/// Types `name` and presses Open.
fn enter_name(dialog: HWND, field: HWND, name: &str) {
    let name = HSTRING::from(name);
    // SAFETY: the text lives until the call returns
    unsafe { SetWindowTextW(field, &name).unwrap() };
    press(dialog, IDOK.0);
}

#[test]
fn a_closed_dialog_is_no_answer() {
    assert_eq!(picked(true, |dialog| press(dialog, IDCANCEL.0)), None);
}

#[test]
fn the_dialog_answers_with_every_file_that_was_chosen() {
    let dir = TempDir::new();
    let paths = [dir.path().join("Büro 年.docx"), dir.path().join("b.pdf")];
    for path in &paths {
        std::fs::write(path, "x").unwrap();
    }
    let names = format!("\"{}\" \"{}\"", "Büro 年.docx", "b.pdf");
    let picked = picked(true, |dialog| {
        // The field for the name is in a combo box in a combo box
        let field =
            wait_for("field for the name", || inside(dialog, &[w!("ComboBoxEx32"), w!("ComboBox"), w!("Edit")]));
        // A folder goes there, and empties the field; the dialog knows no path with "/"
        enter_name(dialog, field, &dir.path().display().to_string().replace('/', r"\"));
        // SAFETY: a window of the open dialog
        wait_for("folder", || (unsafe { GetWindowTextLengthW(field) } == 0).then_some(()));
        enter_name(dialog, field, &names);
    });
    // In the order the dialog likes
    let mut picked = picked.unwrap();
    picked.sort();
    let mut expected = paths.map(|path| PathBuf::from(path.to_str().unwrap().replace('/', r"\"))).to_vec();
    expected.sort();
    assert_eq!(picked, expected);
}
