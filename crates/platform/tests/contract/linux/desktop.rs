//! The clipboard of X11, the idle time and the file dialog. They need a screen: `xvfb-run` has one that nobody sees.

use std::collections::HashMap;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use vd_contracts::EngineError;
use vd_platform::native::{LinuxClipboard, LogindPower, NativeConfig, PortalDialogs, smallest_window};
use vd_platform::{Clipboard, Dialogs, InstanceRole, PickRequest, Platform, Power};
use x11rb::connection::Connection as _;
use x11rb::properties::WmSizeHints;
use x11rb::protocol::Event;
use x11rb::protocol::screensaver::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, CreateWindowAux, PropMode, WindowClass};
use x11rb::wrapper::ConnectionExt as _;
use zbus::message::Header;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use super::{Bus, WAIT};
use crate::TempDir;

/// The X server of the screen stands for the user's: the tests of the clipboard take turns,
/// also with those that open a window (`apps/viewdocs/tests/idle.rs`).
fn turn() -> std::fs::File {
    // SAFETY: called first in a test, which has a process of its own
    unsafe { std::env::remove_var("WAYLAND_DISPLAY") };
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("screen.lock");
    let turn = std::fs::File::create(path).unwrap();
    turn.lock().unwrap();
    turn
}

/// What another program gets when it pastes in this form; `None` when there is nothing in it.
fn pasted(form: &str) -> Option<Vec<u8>> {
    let (connection, screen) = x11rb::connect(None).unwrap();
    let root = connection.setup().roots[screen].root;
    // A window that is never shown receives the answer
    let window = connection.generate_id().unwrap();
    let (class, look) = (WindowClass::INPUT_ONLY, CreateWindowAux::new());
    connection.create_window(0, window, root, 0, 0, 1, 1, 0, class, 0, &look).unwrap();
    let atom = |name: &str| connection.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
    let (clipboard, form, place) = (atom("CLIPBOARD"), atom(form), atom("PASTED"));
    connection.convert_selection(window, clipboard, form, place, x11rb::CURRENT_TIME).unwrap();
    connection.flush().unwrap();
    // The owner answers with an event, and the X server does when there is none
    loop {
        if let Event::SelectionNotify(told) = connection.wait_for_event().unwrap() {
            let got = connection.get_property(false, window, place, AtomEnum::ANY, 0, u32::MAX / 4).unwrap();
            return (told.property != x11rb::NONE).then(|| got.reply().unwrap().value);
        }
    }
}

#[test]
fn another_program_gets_the_last_text_that_was_copied() {
    let _turn = turn();
    // More than one packet of old servers (256 KiB), and letters of several scripts
    let long = "Ünï 文 🙂\n".repeat(40_000);
    for text in ["first", "", &long, "last"] {
        LinuxClipboard.write_text(text).unwrap();
        // As new and as old programs ask
        for form in ["UTF8_STRING", "text/plain;charset=utf-8"] {
            assert!(pasted(form).unwrap() == text.as_bytes(), "{form}, {} bytes", text.len());
        }
    }
    // Programs ask first which forms there are, and one that is not there gets a clear no
    assert_eq!(pasted("TARGETS").unwrap().len(), 3 * 4);
    assert_eq!(pasted("image/png"), None);
}

#[test]
fn a_wayland_that_does_not_take_the_text_leaves_it_to_x11() {
    let _turn = turn();
    LinuxClipboard.write_text("before").unwrap();
    // SAFETY: the threads of the clipboard read no variable
    unsafe { std::env::set_var("WAYLAND_DISPLAY", "wayland-9") };
    LinuxClipboard.write_text("after").unwrap();
    assert_eq!(pasted("UTF8_STRING").as_deref(), Some(&b"after"[..]));
}

#[test]
fn a_copy_that_was_replaced_is_not_kept() {
    let _turn = turn();
    // How many threads still hand out a text
    let serving = || {
        let tasks = std::fs::read_dir("/proc/self/task").unwrap();
        let names = tasks.filter_map(|task| std::fs::read_to_string(task.unwrap().path().join("comm")).ok());
        names.filter(|name| name.trim() == "clipboard").count()
    };
    // Each holds its text for the other programs, so without an end the texts of a day would add up
    for text in ["one", "two", "three"] {
        LinuxClipboard.write_text(text).unwrap();
        assert_eq!(pasted("UTF8_STRING").as_deref(), Some(text.as_bytes()));
    }
    // The server tells the older ones a moment later
    let start = std::time::Instant::now();
    while serving() > 1 {
        assert!(start.elapsed() < WAIT, "{} texts are still kept", serving());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(serving(), 1);
}

#[test]
fn a_text_that_the_screen_cannot_take_is_an_error_and_the_last_one_stays() {
    let _turn = turn();
    LinuxClipboard.write_text("kept").unwrap();
    // More than one message to the X server may hold
    let refused = LinuxClipboard.write_text(&"x".repeat(64 * 1024 * 1024));
    assert_eq!(refused, Err(EngineError::Engine { message: "clipboard: Linux refused".into() }));
    assert_eq!(pasted("UTF8_STRING").as_deref(), Some(&b"kept"[..]));
}

#[test]
fn a_computer_without_a_screen_has_no_clipboard_and_no_idle_time() {
    let _turn = turn();
    // SAFETY: the only thread of this test
    unsafe { std::env::set_var("DISPLAY", ":4095") };
    assert!(LinuxClipboard.write_text("x").is_err());
    assert!(LogindPower.idle_seconds().is_err());
}

#[test]
fn idle_time_is_that_of_the_screen_in_seconds() {
    let _turn = turn();
    let idle_ms = || {
        let (connection, screen) = x11rb::connect(None).unwrap();
        let root = connection.setup().roots[screen].root;
        connection.screensaver_query_info(root).unwrap().reply().unwrap().ms_since_user_input
    };
    // At least a second, or a wrong unit would go unnoticed
    while idle_ms() < 1100 {
        std::thread::sleep(Duration::from_millis(50));
    }
    let (before, seconds, after) = (idle_ms(), LogindPower.idle_seconds().unwrap(), idle_ms());
    // A key pressed between the looks starts the count again
    let is_between = (u64::from(before) / 1000..=u64::from(after) / 1000).contains(&seconds);
    assert!(is_between || after < before, "{before} ms, {seconds} s, {after} ms");
    // Wayland does not tell X11 about the user, who would look idle
    // SAFETY: the only thread of this test
    unsafe { std::env::set_var("WAYLAND_DISPLAY", "wayland-9") };
    assert_eq!(LogindPower.idle_seconds(), crate::unsupported("idle-time"));
}

#[test]
fn the_app_gets_the_services_of_linux() {
    let _turn = turn();
    let _bus = Bus::new();
    let dir = TempDir::new();
    let data = dir.path().join("data");
    // As the app itself asks for them
    let config = NativeConfig { is_e2e: true, data_override: Some(data), font_pack_dir: dir.path().to_path_buf() };
    let platform = Platform::native(config).unwrap();
    platform.clipboard.write_text("wired").unwrap();
    assert_eq!(pasted("UTF8_STRING").as_deref(), Some(&b"wired"[..]));
    assert_eq!(platform.single_instance.acquire(&[], Box::new(|_| {})), Ok(InstanceRole::Primary));
    // It has asked for a portal, and there is none
    let request = PickRequest { extensions: Vec::new(), multiple: false };
    let refused = Err(EngineError::Engine { message: "dialogs: Linux refused".into() });
    assert_eq!(platform.dialogs.pick_files(&request), refused);
}

/// What the user does with the dialog.
#[derive(Clone)]
enum User {
    Chooses(Vec<String>),
    Ends(u32),
    /// The portal crashes while the dialog is open.
    Crash,
}

type Asked = Arc<Mutex<Vec<(String, HashMap<String, OwnedValue>)>>>;

struct Chooser {
    user: User,
    asked: Asked,
}

#[zbus::interface(name = "org.freedesktop.portal.FileChooser")]
impl Chooser {
    async fn open_file(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
        parent: String,
        _title: &str,
        options: HashMap<String, OwnedValue>,
    ) -> OwnedObjectPath {
        self.asked.lock().unwrap().push((parent, options));
        let dialog = ObjectPath::try_from("/org/freedesktop/portal/desktop/request/1_1/t").unwrap();
        let results: HashMap<&str, Value<'_>> = match &self.user {
            User::Chooses(files) => HashMap::from([("uris", Value::from(files.clone()))]),
            _ => HashMap::new(),
        };
        // Only the caller is told
        let (sender, interface) = (header.sender().unwrap().to_owned(), "org.freedesktop.portal.Request");
        let other = "/org/freedesktop/portal/desktop/request/1_1/other";
        // The dialog of someone else first; then the answer, which may overtake the name of the dialog
        bus.emit_signal(None::<&str>, other, interface, "Response", &(1u32, HashMap::<&str, Value<'_>>::new()))
            .await
            .unwrap();
        // How the dialog ends for the app
        let ending = match self.user {
            User::Chooses(_) => 0,
            User::Ends(ending) => ending,
            User::Crash => {
                let bus = bus.clone();
                // After the answer with the name of the dialog
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(200));
                    zbus::block_on(bus.close()).unwrap();
                });
                return dialog.into();
            }
        };
        bus.emit_signal(Some(sender), &dialog, interface, "Response", &(ending, results)).await.unwrap();
        dialog.into()
    }
}

/// The answer of the dialog, and what the portal was asked for.
fn picked(user: User, multiple: bool) -> (vd_platform::Result<Option<Vec<PathBuf>>>, Asked) {
    let bus = Bus::new();
    let asked = Asked::default();
    let chooser = Chooser { user, asked: asked.clone() };
    // It has its name only once it can answer
    let portal = bus.connect().serve_at("/org/freedesktop/portal/desktop", chooser).unwrap();
    let _portal = portal.name("org.freedesktop.portal.Desktop").unwrap().build().unwrap();
    let request = PickRequest { extensions: vec!["docx".into(), "mp3".into()], multiple };
    // In a thread, so that a dialog that never answers fails the test instead of stopping it
    let (send, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(PortalDialogs.pick_files(&request)));
    (answer.recv_timeout(WAIT).expect("no answer"), asked)
}

#[test]
fn the_dialog_answers_with_every_file_that_was_chosen() {
    let files = ["file:///tmp/B%C3%BCro%20%E5%B9%B4.docx", "file:///tmp/100%25.mp3", "file:///tmp/%FF.docx"];
    let (answer, asked) = picked(User::Chooses(files.map(str::to_owned).to_vec()), true);
    let answer = answer.unwrap().unwrap();
    // Names are bytes: the last one is no text
    let names: Vec<&[u8]> = answer.iter().map(|path| path.as_os_str().as_bytes()).collect();
    assert_eq!(names, ["/tmp/Büro 年.docx".as_bytes(), b"/tmp/100%.mp3", b"/tmp/\xff.docx"]);
    let asked = asked.lock().unwrap();
    let [(_, options)] = &asked[..] else { panic!("one dialog") };
    assert_eq!(options["multiple"], OwnedValue::from(true));
    // One filter, for both cases of each letter; no "All files"
    let filters: Vec<(String, Vec<(u32, String)>)> = options["filters"].try_clone().unwrap().try_into().unwrap();
    let patterns = vec![(0, "*.[dD][oO][cC][xX]".to_owned()), (0, "*.[mM][pP]3".to_owned())];
    assert_eq!(filters, [("Documents".to_owned(), patterns)]);
}

#[test]
fn a_closed_dialog_is_no_answer() {
    let (answer, asked) = picked(User::Ends(1), false);
    assert_eq!(answer, Ok(None));
    assert_eq!(asked.lock().unwrap()[0].1["multiple"], OwnedValue::from(false));
}

#[test]
fn a_dialog_that_fails_is_an_error_and_not_a_hang() {
    let refused = Err(EngineError::Engine { message: "dialogs: Linux refused".into() });
    assert_eq!(picked(User::Ends(2), true).0, refused);
}

#[test]
fn a_portal_that_crashes_under_the_dialog_does_not_freeze_the_app() {
    let refused = Err(EngineError::Engine { message: "dialogs: Linux refused".into() });
    assert_eq!(picked(User::Crash, true).0, refused);
}

#[test]
fn a_desktop_without_a_portal_has_no_dialog() {
    let _bus = Bus::new();
    let request = PickRequest { extensions: vec!["docx".into()], multiple: true };
    assert!(PortalDialogs.pick_files(&request).is_err());
}

/// A window as its program shows it, with the smallest size that the program allows. It is there once the desktop lists it.
fn show(connection: &impl x11rb::connection::Connection, screen: usize, pid: u32, smallest: (i32, i32)) -> u32 {
    let root = connection.setup().roots[screen].root;
    let window = connection.generate_id().unwrap();
    let (class, look) = (WindowClass::INPUT_OUTPUT, CreateWindowAux::new());
    connection.create_window(0, window, root, 0, 0, 600, 400, 0, class, 0, &look).unwrap();
    let atom = |name: &str| connection.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
    // Whose window it is, and how small it may get
    let (replace, number) = (PropMode::REPLACE, AtomEnum::CARDINAL);
    connection.change_property32(replace, window, atom("_NET_WM_PID"), number, &[pid]).unwrap();
    let hints = WmSizeHints { min_size: Some(smallest), ..WmSizeHints::new() };
    hints.set_normal_hints(connection, window).unwrap();
    // Shown, and sent to the server at once
    connection.map_window(window).unwrap();
    connection.flush().unwrap();
    // The window manager gives a new window the focus
    let start = std::time::Instant::now();
    let is_in_front = || {
        let front = connection.get_property(false, root, atom("_NET_ACTIVE_WINDOW"), AtomEnum::WINDOW, 0, 1).unwrap();
        front.reply().unwrap().value32().is_some_and(|mut front| front.next() == Some(window))
    };
    while !is_in_front() {
        assert!(start.elapsed() < WAIT, "this test needs a window manager");
        std::thread::sleep(Duration::from_millis(20));
    }
    window
}

#[test]
fn only_a_window_of_this_app_is_asked_for_its_smallest_size_and_put_under_the_dialog() {
    let _turn = turn();
    let (connection, screen) = x11rb::connect(None).unwrap();
    let parent = || picked(User::Ends(1), false).1.lock().unwrap()[0].0.clone();
    // Another program is in front: the dialog belongs to no window
    show(&connection, screen, 1, (100, 100));
    assert_eq!((smallest_window(), parent()), (None, String::new()));
    // Then this one
    let window = show(&connection, screen, std::process::id(), (480, 360));
    assert_eq!((smallest_window(), parent()), (Some([480, 360]), format!("x11:{window:x}")));
}
