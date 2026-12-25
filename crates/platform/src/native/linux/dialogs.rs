//! The open-file dialog of the desktop, through its portal (`$SRC` `main/file-gateway.ts` `pickFiles`).

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::time::Duration;

use zbus::blocking::{Connection, MessageIterator, Proxy, connection::Builder, fdo::DBusProxy};
use zbus::message::Message;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use super::window::front;
use super::{PORTAL, PORTAL_PATH, connected, failed};
use crate::{Dialogs, PickRequest, Result};

/// How the dialog ended, as the portal numbers it.
const CHOSEN: u32 = 0;
const CANCELLED: u32 = 1;

/// The first dialog can have to wait until the system has started the portal; D-Bus itself allows a service as long.
const PATIENCE: Duration = Duration::from_secs(25);

type Failure = Box<dyn std::error::Error>;

#[derive(Clone, Copy, Debug, Default)]
pub struct PortalDialogs;

impl Dialogs for PortalDialogs {
    fn pick_files(&self, request: &PickRequest) -> Result<Option<Vec<PathBuf>>> {
        pick(request).map_err(|_| failed("dialogs"))
    }
}

/// `docx` → `*.[dD][oO][cC][xX]`: the portal tells upper from lower case, and people's files do not care.
fn pattern(extension: &str) -> String {
    let letter = |c: char| {
        // A digit has only one form
        if c.is_ascii_alphabetic() {
            format!("[{}{}]", c.to_ascii_lowercase(), c.to_ascii_uppercase())
        } else {
            c.to_string()
        }
    };
    // Any name before the dot
    std::iter::once("*.".to_owned()).chain(extension.chars().map(letter)).collect()
}

fn pick(request: &PickRequest) -> std::result::Result<Option<Vec<PathBuf>>, Failure> {
    // A connection of its own: everything that arrives on it is about this dialog
    let bus = connected(Builder::session(), PATIENCE)?;
    let messages = MessageIterator::from(&bus);
    // Before the dialog is there, so that no quick answer is missed. Also when the portal ends, or the app would wait for ever
    let rules = DBusProxy::new(&bus)?;
    let ends = format!("type='signal',member='NameOwnerChanged',arg0='{PORTAL}',arg2=''");
    for rule in ["type='signal',interface='org.freedesktop.portal.Request',member='Response'", &ends] {
        rules.add_match_rule(zbus::MatchRule::try_from(rule)?)?;
    }
    let dialog = open(&bus, request)?;
    // Answers to other dialogs may pass by
    for message in messages {
        let message = message?;
        let (header, member) = (message.header(), message.header().member().map(ToString::to_string));
        match member.as_deref() {
            Some("Response") if header.path().is_some_and(|path| path == &*dialog) => return answer(&message),
            Some("NameOwnerChanged") => break,
            _ => {}
        }
    }
    Err("the portal has ended".into())
}

/// Shows the dialog and returns its name.
fn open(bus: &Connection, request: &PickRequest) -> std::result::Result<OwnedObjectPath, Failure> {
    // One filter; "All files" is deliberately absent, as in `$SRC`. The 0 says that these are patterns
    let patterns: Vec<(u32, String)> = request.extensions.iter().map(|name| (0, pattern(name))).collect();
    let options: HashMap<&str, Value<'_>> = HashMap::from([
        ("multiple", Value::from(request.multiple)),
        ("modal", Value::from(true)),
        ("filters", Value::from(vec![("Documents", patterns)])),
    ]);
    // Without a parent the dialog stands alone
    let portal = Proxy::new(bus, PORTAL, PORTAL_PATH, "org.freedesktop.portal.FileChooser")?;
    Ok(portal.call("OpenFile", &(front().unwrap_or_default(), "Open", options))?)
}

/// The files of the answer. The user who closes the dialog is no error.
fn answer(message: &Message) -> std::result::Result<Option<Vec<PathBuf>>, Failure> {
    let (ending, mut results): (u32, HashMap<String, OwnedValue>) = message.body().deserialize()?;
    match ending {
        CHOSEN => {
            let files = Vec::<String>::try_from(results.remove("uris").ok_or("no files")?)?;
            // Only files with a path can be read
            Ok(Some(files.iter().filter_map(|uri| path_of(uri)).collect()))
        }
        CANCELLED => Ok(None),
        // The portal could not show it
        _ => Err("no dialog".into()),
    }
}

/// `file:///a%20b` → `/a b`. Names on Linux are bytes, so they need not be text.
fn path_of(uri: &str) -> Option<PathBuf> {
    let mut rest = uri.strip_prefix("file://")?.bytes();
    let mut path = Vec::new();
    while let Some(byte) = rest.next() {
        // Two hexadecimal digits stand for a byte
        path.push(if byte == b'%' {
            let digit = |digit: Option<u8>| char::from(digit?).to_digit(16);
            u8::try_from(digit(rest.next())? * 16 + digit(rest.next())?).ok()?
        } else {
            byte
        });
    }
    // Not text: a name may hold any byte
    Some(PathBuf::from(OsString::from_vec(path)))
}
