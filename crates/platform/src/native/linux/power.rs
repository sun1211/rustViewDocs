//! Sleep and lock from logind, idle time from X11 (`$SRC` `main/main.ts` `watchPower`).

use vd_contracts::EngineError;
use x11rb::connection::Connection as _;
use x11rb::protocol::screensaver::ConnectionExt as _;
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator, Proxy, connection::Builder};
use zbus::message::{Message, Type};
use zbus::names::InterfaceName;
use zbus::zvariant::{OwnedObjectPath, Value};

use super::{PATIENCE, connected, failed, is_wayland};
use crate::{Power, PowerEvent, PowerListener, Result};

const LOGIND: &str = "org.freedesktop.login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";

#[derive(Clone, Copy, Debug, Default)]
pub struct LogindPower;

impl Power for LogindPower {
    fn subscribe(&self, listener: PowerListener) -> Result<()> {
        let (bus, session, signals) = signals().map_err(|_| failed("power"))?;
        // Sleeps until logind says something, and ends with the app
        std::thread::Builder::new()
            .name("power".into())
            .spawn(move || {
                // The connection lives as long as its signals
                let _bus = bus;
                let events =
                    signals.map_while(zbus::Result::ok).filter_map(|signal| event_of(&signal, session.as_ref()));
                events.for_each(listener);
            })
            .map_err(|_| failed("power"))?;
        Ok(())
    }

    fn idle_seconds(&self) -> Result<u64> {
        // There X11 only hears of the input to its own programs, and would call a busy user idle
        if is_wayland() {
            return Err(EngineError::UnsupportedOnPlatform { feature: "idle-time".into() });
        }
        idle_ms().map(|ms| u64::from(ms) / 1000).map_err(|_| failed("power"))
    }
}

fn signals() -> zbus::Result<(Connection, Option<OwnedObjectPath>, MessageIterator)> {
    let bus = connected(Builder::system(), PATIENCE)?;
    let manager = Proxy::new(&bus, LOGIND, "/org/freedesktop/login1", MANAGER)?;
    // Listening alone would also succeed on a system without logind
    manager.get_property::<bool>("PreparingForSleep")?;
    // `auto` is the session of the user on the screen, also for an app that was started outside of it. Without one there is
    // still sleep
    let session = manager.call("GetSession", &("auto",)).ok();
    let rule = MatchRule::builder().msg_type(Type::Signal).sender(LOGIND)?.build();
    let signals = MessageIterator::for_match_rule(rule, &bus, None)?;
    Ok((bus, session, signals))
}

/// What a signal of logind means for the app. Waking up and unlocking release nothing, so they are not told.
fn event_of(signal: &Message, session: Option<&OwnedObjectPath>) -> Option<PowerEvent> {
    let (header, body) = (signal.header(), signal.body());
    let is_own = session.is_some_and(|own| header.path().is_some_and(|path| path == &**own));
    // Another user's session on the same computer is locked by itself
    match header.member()?.as_str() {
        "PrepareForSleep" => body.deserialize::<bool>().ok()?.then_some(PowerEvent::Suspend),
        // Desktops lock by themselves and leave this note; the signal `Lock` only asks them to
        "PropertiesChanged" if is_own => {
            let (interface, changed, _): (InterfaceName<'_>, std::collections::HashMap<&str, Value<'_>>, Vec<&str>) =
                body.deserialize().ok()?;
            let is_locked = changed.get("LockedHint") == Some(&Value::Bool(true));
            (interface == SESSION && is_locked).then_some(PowerEvent::LockScreen)
        }
        _ => None,
    }
}

/// Milliseconds since the last input to the screen.
fn idle_ms() -> std::result::Result<u32, Box<dyn std::error::Error>> {
    // Asked once a minute, so nothing is kept open for it
    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots.get(screen).ok_or("no screen")?.root;
    Ok(connection.screensaver_query_info(root)?.reply()?.ms_since_user_input)
}
