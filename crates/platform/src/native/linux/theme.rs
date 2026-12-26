//! Dark or light, and animations on or off, as the desktop portal tells them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};

use vd_contracts::AppTheme;
use zbus::blocking::{Connection, MessageIterator, Proxy, connection::Builder};
use zbus::zvariant::{OwnedValue, Value};
use zbus::{MatchRule, message::Type};

use super::{PATIENCE, PORTAL, PORTAL_PATH, connected};
use crate::{Result, SystemTheme};

const SETTINGS: &str = "org.freedesktop.portal.Settings";

/// The settings of the user's desktop. A system without a portal is light and animated, as Electron takes it.
#[derive(Default)]
pub struct PortalTheme {
    /// Kept up to date by a thread, because it is asked for in every frame.
    is_reduced: Arc<AtomicBool>,
    is_followed: Once,
}

impl SystemTheme for PortalTheme {
    fn theme(&self) -> Result<AppTheme> {
        let connection = connected(Builder::session(), PATIENCE).ok();
        let scheme = connection.and_then(|bus| setting(&bus, "org.freedesktop.appearance", "color-scheme"));
        // 1 is "prefers dark", 2 "prefers light" and 0 no preference
        let is_dark = scheme.is_some_and(|scheme| u32::try_from(scheme) == Ok(1));
        Ok(if is_dark { AppTheme::Dark } else { AppTheme::Light })
    }

    fn is_motion_reduced(&self) -> Result<bool> {
        // The first frame does not wait for the answer
        self.is_followed.call_once(|| {
            let is_reduced = Arc::clone(&self.is_reduced);
            // Without the thread animations stay on; it ends with the app
            std::thread::Builder::new().name("motion".into()).spawn(move || follow_motion(&is_reduced)).ok();
        });
        Ok(self.is_reduced.load(Ordering::Relaxed))
    }
}

/// Reads the setting, and again after every change of a setting. Ends when there is no bus.
fn follow_motion(is_reduced: &AtomicBool) -> Option<()> {
    let bus = connected(Builder::session(), PATIENCE).ok()?;
    let rule = MatchRule::builder().msg_type(Type::Signal).interface(SETTINGS).ok()?.member("SettingChanged").ok()?;
    // Before the first look, so that no change falls between the two
    let mut changes = MessageIterator::for_match_rule(rule.build(), &bus, None).ok()?;
    // The settings are read anew, whichever of them has changed
    loop {
        is_reduced.store(asks_for_less(&bus), Ordering::Relaxed);
        changes.next()?.ok()?;
    }
}

fn asks_for_less(bus: &Connection) -> bool {
    // The setting of every desktop, and the one GNOME had before it
    let reduced = setting(bus, "org.freedesktop.appearance", "reduced-motion");
    let animations = setting(bus, "org.gnome.desktop.interface", "enable-animations");
    reduced.is_some_and(|value| u32::try_from(value) == Ok(1))
        || animations.is_some_and(|value| bool::try_from(value) == Ok(false))
}

/// One setting; `None` when the portal, or the setting in it, is missing.
fn setting(bus: &Connection, namespace: &str, key: &str) -> Option<OwnedValue> {
    let portal = Proxy::new(bus, PORTAL, PORTAL_PATH, SETTINGS).ok()?;
    // `Read` is in every version of the portal. It wraps the value once more than it should
    let value: OwnedValue = portal.call("Read", &(namespace, key)).ok()?;
    match Value::from(value) {
        Value::Value(inner) => inner.try_to_owned().ok(),
        value => value.try_to_owned().ok(),
    }
}
