//! Services without a window: theme, links, power, and one running app.

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use vd_contracts::{AppTheme, EngineError};
use vd_platform::native::{LogindPower, NativeConfig, PortalTheme, SocketSingleInstance, XdgLinkLauncher};
use vd_platform::{InstanceRole, LinkLauncher, Platform, Power, PowerEvent, SingleInstance, SystemTheme};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use super::{Bus, WAIT};
use crate::TempDir;

/// Long enough for something to arrive that should not.
const QUIET: Duration = Duration::from_millis(300);
const DARKNESS: (&str, &str) = ("org.freedesktop.appearance", "color-scheme");

/// The settings of a desktop, by group and name.
#[derive(Clone, Default)]
struct Settings(Arc<Mutex<HashMap<(String, String), OwnedValue>>>);

impl Settings {
    fn set(&self, (group, name): (&str, &str), value: impl Into<Value<'static>>) {
        let value = value.into().try_to_owned().unwrap();
        self.0.lock().unwrap().insert((group.to_owned(), name.to_owned()), value);
    }
}

#[zbus::interface(name = "org.freedesktop.portal.Settings")]
impl Settings {
    /// Wraps the value a second time, as every version of the real one does.
    fn read(&self, namespace: &str, key: &str) -> zbus::fdo::Result<OwnedValue> {
        let settings = self.0.lock().unwrap();
        let value = settings.get(&(namespace.to_owned(), key.to_owned()));
        // Desktops know different settings
        let value = value.ok_or_else(|| zbus::fdo::Error::Failed("not found".into()))?;
        Ok(Value::Value(Box::new(Value::from(value.try_clone().unwrap()))).try_to_owned().unwrap())
    }

    #[zbus(signal)]
    async fn setting_changed(at: &SignalEmitter<'_>, group: &str, name: &str, value: Value<'_>) -> zbus::Result<()>;
}

/// A portal that waits for something that never comes.
struct Hanging;

#[zbus::interface(name = "org.freedesktop.portal.Settings")]
impl Hanging {
    async fn read(&self, _namespace: &str, _key: &str) -> u32 {
        std::future::pending().await
    }
}

fn portal(bus: &Bus, settings: &Settings) -> zbus::blocking::Connection {
    let at = "/org/freedesktop/portal/desktop";
    let portal = bus.connect().serve_at(at, settings.clone()).unwrap();
    portal.name("org.freedesktop.portal.Desktop").unwrap().build().unwrap()
}

#[test]
fn the_theme_is_the_one_of_the_desktop() {
    let bus = Bus::new();
    // Without a portal, and with one that does not know the setting, as v1.0: light
    assert_eq!(PortalTheme::default().theme(), Ok(AppTheme::Light));
    let settings = Settings::default();
    let _portal = portal(&bus, &settings);
    assert_eq!(PortalTheme::default().theme(), Ok(AppTheme::Light));
    // No preference, dark, light, and a number that no version has
    for (number, expected) in [(0u32, AppTheme::Light), (1, AppTheme::Dark), (2, AppTheme::Light), (3, AppTheme::Light)]
    {
        settings.set(DARKNESS, number);
        assert_eq!(PortalTheme::default().theme(), Ok(expected), "{number}");
    }
    // Of another kind than it should be
    settings.set(DARKNESS, "dark");
    assert_eq!(PortalTheme::default().theme(), Ok(AppTheme::Light));
}

#[test]
fn a_portal_that_never_answers_does_not_keep_the_app() {
    let bus = Bus::new();
    let portal = bus.connect().serve_at("/org/freedesktop/portal/desktop", Hanging).unwrap();
    let _portal = portal.name("org.freedesktop.portal.Desktop").unwrap().build().unwrap();
    let start = Instant::now();
    assert_eq!(PortalTheme::default().theme(), Ok(AppTheme::Light));
    // It did wait: else nobody would have hung
    assert!((1..10).contains(&start.elapsed().as_secs()), "{:?}", start.elapsed());
}

#[test]
fn animations_follow_the_desktop_while_the_app_runs() {
    let bus = Bus::new();
    let settings = Settings::default();
    let portal = portal(&bus, &settings);
    let theme = PortalTheme::default();
    let becomes = |expected| {
        let deadline = Instant::now() + WAIT;
        // Told by a signal, which needs a moment
        while theme.is_motion_reduced() != Ok(expected) {
            assert!(Instant::now() < deadline, "not {expected}");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    becomes(false);
    // Only the names matter: the app reads the value itself
    let emit = |setting: (&str, &str)| {
        let at = "/org/freedesktop/portal/desktop";
        let body = (setting.0, setting.1, Value::from(0u32));
        portal.emit_signal(None::<&str>, at, "org.freedesktop.portal.Settings", "SettingChanged", &body).unwrap();
    };
    // The setting of GNOME, then the one of all desktops
    let (gnome, all) = (("org.gnome.desktop.interface", "enable-animations"), (DARKNESS.0, "reduced-motion"));
    // The thread that listens may still be starting; what is set before it listens it reads by itself
    settings.set(gnome, false);
    emit(gnome);
    becomes(true);
    settings.set(gnome, true);
    emit(gnome);
    becomes(false);
    settings.set(all, 1u32);
    emit(all);
    becomes(true);
}

/// Puts a program named `xdg-open` before that of the system.
fn stand_in(dir: &TempDir, script: &str) {
    let program = dir.path().join("xdg-open");
    std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    // SAFETY: called first in a test, which has a process of its own
    unsafe { std::env::set_var("PATH", path) };
}

#[test]
fn a_link_reaches_the_browser_as_it_is_and_nothing_else_does() {
    let dir = TempDir::new();
    let heard = dir.path().join("heard");
    stand_in(&dir, &format!("printf '%s|' \"$#\" \"$1\" >> '{}'", heard.display()));
    // Each of these would open a file or a program, or be taken for an option
    for url in ["/etc/passwd", "file:///etc/passwd", "javascript:alert(1)", "--help", " https://a", ""] {
        assert_eq!(XdgLinkLauncher.open(url), Err(EngineError::Validation { field: "url".into() }), "{url}");
    }
    assert!(!heard.exists());
    // What a shell would run or split arrives as one text
    let url = "HTTPS://example.org/?a=1&b=$(id);' x";
    assert_eq!(XdgLinkLauncher.open(url), Ok(()));
    assert_eq!(XdgLinkLauncher.open("mailto:a@example.org"), Ok(()));
    assert_eq!(std::fs::read_to_string(heard).unwrap(), format!("1|{url}|1|mailto:a@example.org|"));
}

#[test]
fn a_computer_without_a_browser_says_so_and_a_browser_that_stays_is_not_waited_for() {
    let dir = TempDir::new();
    let refused = Err(EngineError::Engine { message: "links: Linux refused".into() });
    // 3 is "no program for it"
    stand_in(&dir, "exit 3");
    assert_eq!(XdgLinkLauncher.open("https://example.org"), refused);
    // The browser runs in the program that was started
    stand_in(&dir, "exec sleep 15");
    let start = Instant::now();
    assert_eq!(XdgLinkLauncher.open("https://example.org"), Ok(()));
    assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
    // Not even the program to ask
    // SAFETY: the threads that are left only wait
    unsafe { std::env::set_var("PATH", "/nonexistent") };
    assert_eq!(XdgLinkLauncher.open("https://example.org"), refused);
}

#[test]
fn a_video_of_a_slide_reaches_the_player_of_the_system() {
    let dir = TempDir::new();
    let heard = dir.path().join("heard");
    // What the player reads, and under which ending
    stand_in(&dir, &format!("cat \"$1\" > '{0}'; printf '|%s' \"${{1##*.}}\" >> '{0}'", heard.display()));
    let config = NativeConfig {
        is_e2e: true,
        data_override: Some(dir.path().join("data")),
        font_pack_dir: dir.path().to_path_buf(),
    };
    // The whole way of the app, down to the program that is started
    Platform::native(config).unwrap().media.play("video/mp4", b"moving").unwrap();
    assert_eq!(std::fs::read_to_string(heard).unwrap(), "moving|mp4");
}

/// Logind, as far as the app asks it.
struct Logind;

const SESSION: &str = "/org/freedesktop/login1/session/_32";

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Logind {
    fn get_session(&self, id: &str) -> zbus::fdo::Result<OwnedObjectPath> {
        // `auto` is how the caller asks for its own
        let own = (id == "auto").then(|| ObjectPath::try_from(SESSION).unwrap().into());
        own.ok_or_else(|| zbus::fdo::Error::Failed("no session".into()))
    }

    #[zbus(property)]
    fn preparing_for_sleep(&self) -> bool {
        false
    }
}

#[test]
fn sleep_and_lock_are_told_and_their_ends_are_not() {
    let bus = Bus::new();
    // A system without logind says that it cannot tell
    assert!(LogindPower.subscribe(Box::new(|_| {})).is_err());
    let logind = bus.connect().serve_at("/org/freedesktop/login1", Logind).unwrap();
    let logind = logind.name("org.freedesktop.login1").unwrap().build().unwrap();
    let (send, events) = channel();
    LogindPower.subscribe(Box::new(move |event| send.send(event).unwrap())).unwrap();
    let sleep = |is_start: bool| {
        let (at, interface) = ("/org/freedesktop/login1", "org.freedesktop.login1.Manager");
        logind.emit_signal(None::<&str>, at, interface, "PrepareForSleep", &is_start).unwrap();
    };
    // A lock is a property of the session that changes
    let lock = |session: &str, is_locked: bool| {
        let changed = HashMap::from([("LockedHint", Value::from(is_locked))]);
        let body = ("org.freedesktop.login1.Session", changed, Vec::<&str>::new());
        let interface = "org.freedesktop.DBus.Properties";
        logind.emit_signal(None::<&str>, session, interface, "PropertiesChanged", &body).unwrap();
    };
    // Each with its end
    sleep(true);
    sleep(false);
    assert_eq!(events.recv_timeout(WAIT), Ok(PowerEvent::Suspend));
    // The session of someone else on the same computer
    lock("/org/freedesktop/login1/session/_33", true);
    assert!(events.recv_timeout(QUIET).is_err());
    lock(SESSION, true);
    assert_eq!(events.recv_timeout(WAIT), Ok(PowerEvent::LockScreen));
    // Unlocked again
    lock(SESSION, false);
    assert!(events.recv_timeout(QUIET).is_err());
}

/// The first launch with a data folder, and what later ones hand to it.
fn first(instance: &SocketSingleInstance) -> Receiver<Vec<String>> {
    let (send, received) = channel();
    // Its own file must not show up among those it hears of
    let role = instance.acquire(&["own.pdf".into()], Box::new(move |args| drop(send.send(args))));
    assert_eq!(role, Ok(InstanceRole::Primary));
    received
}

fn is_secondary(instance: &SocketSingleInstance, args: &[String]) {
    let role = instance.acquire(args, Box::new(|_| panic!("a later launch receives nothing")));
    assert_eq!(role, Ok(InstanceRole::Secondary));
}

#[test]
fn a_later_launch_hands_its_arguments_to_the_first() {
    let dir = TempDir::new();
    let instance = SocketSingleInstance::new(dir.path());
    let received = first(&instance);
    // Any letter, a quote and a line break arrive as they were; a launch without files arrives too
    let args = vec!["/home/a/年度 “x”.docx".to_owned(), "a\n\"b\"".to_owned()];
    is_secondary(&instance, &args);
    is_secondary(&instance, &[]);
    assert_eq!(received.recv_timeout(WAIT), Ok(args));
    assert_eq!(received.recv_timeout(WAIT), Ok(Vec::new()));
    // Its own arguments never come back to it
    assert!(received.recv_timeout(QUIET).is_err());
    // Another data folder is another app
    first(&SocketSingleInstance::new(TempDir::new().path()));
}

#[test]
fn many_launches_at_once_are_all_heard_and_none_becomes_a_second_app() {
    let dir = TempDir::new();
    let received = first(&SocketSingleInstance::new(dir.path()));
    std::thread::scope(|scope| {
        // Opening many files in a file manager can start one launch for each
        for index in 0..40 {
            let path = dir.path();
            scope.spawn(move || is_secondary(&SocketSingleInstance::new(path), &[index.to_string()]));
        }
    });
    // Any order, but each exactly once
    let mut heard: Vec<u32> = (0..40).map(|_| received.recv_timeout(WAIT).unwrap()[0].parse().unwrap()).collect();
    heard.sort_unstable();
    assert_eq!(heard, (0..40).collect::<Vec<_>>());
}

#[test]
fn a_launch_with_as_many_files_as_linux_allows_is_heard() {
    let dir = TempDir::new();
    let instance = SocketSingleInstance::new(dir.path());
    let received = first(&instance);
    // A command line has 2 MiB; a control character takes six bytes in the message
    let args = vec!["\u{1}".repeat(1024); 2048];
    is_secondary(&instance, &args);
    assert!(received.recv_timeout(WAIT).unwrap() == args);
}

#[test]
fn a_launch_that_the_first_app_never_hears_gives_up_and_its_files_open_only_once() {
    let dir = TempDir::new();
    let instance = SocketSingleInstance::new(dir.path());
    // The first app hangs with the first launch it hears
    let ((heard, received), (end, wait)) = (channel(), channel::<()>());
    let wait = Mutex::new(wait);
    let listener = move |args: Vec<String>| {
        heard.send(args).ok();
        wait.lock().unwrap().recv().ok();
    };
    assert_eq!(instance.acquire(&[], Box::new(listener)), Ok(InstanceRole::Primary));
    is_secondary(&instance, &["a".into()]);
    assert_eq!(received.recv_timeout(WAIT), Ok(vec!["a".to_owned()]));
    // In a thread, so that one that waits for ever fails this test instead of stopping it
    let (answer, answered) = channel();
    std::thread::spawn(move || answer.send(instance.acquire(&["b".into()], Box::new(|_| {}))));
    assert!(answered.recv_timeout(WAIT).unwrap().is_err());
    // It has opened its own window by now, so the first app must not show the file as well
    drop(end);
    assert!(received.recv_timeout(QUIET).is_err());
}

#[test]
fn a_name_is_free_again_when_the_app_was_killed() {
    let dir = TempDir::new();
    let stub = env!("CARGO_BIN_EXE_vd-platform-engine-stub");
    let mut app = std::process::Command::new(stub);
    let mut app = app.arg("--instance").arg(dir.path()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    // It says so when it has the name
    std::io::Read::read_exact(app.stdout.as_mut().unwrap(), &mut [0]).unwrap();
    is_secondary(&SocketSingleInstance::new(dir.path()), &[]);
    // Without a chance to clean up
    app.kill().unwrap();
    app.wait().unwrap();
    first(&SocketSingleInstance::new(dir.path()));
}
