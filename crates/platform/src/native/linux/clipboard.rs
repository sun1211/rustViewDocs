//! Text on the clipboard (`$SRC` Electron `clipboard`). On Linux the program that has copied keeps the text and hands it out.

use wl_clipboard_rs::copy::{MimeType, Options, Source};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
    SelectionRequestEvent, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::{failed, is_wayland};
use crate::{Clipboard, Result};

type Failure = Box<dyn std::error::Error>;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        UTF8_STRING,
        PLAIN: b"text/plain;charset=utf-8",
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LinuxClipboard;

impl Clipboard for LinuxClipboard {
    fn write_text(&self, text: &str) -> Result<()> {
        // A compositor without the protocol for it still passes on what an X11 program copies
        if is_wayland() && write_to_wayland(text).is_ok() {
            return Ok(());
        }
        write_to_x11(text).map_err(|_| failed("clipboard"))
    }
}

/// Handed out by a thread of the library until another program copies.
fn write_to_wayland(text: &str) -> std::result::Result<(), wl_clipboard_rs::copy::Error> {
    Options::new().copy(Source::Bytes(text.as_bytes().into()), MimeType::Text)
}

fn write_to_x11(text: &str) -> std::result::Result<(), Failure> {
    let (connection, screen) = x11rb::connect(None)?;
    // Longer texts would need to be sent in pieces
    if text.len() >= connection.maximum_request_bytes().saturating_sub(1024) {
        return Err("too long".into());
    }
    let atoms = Atoms::new(&connection)?.reply()?;
    let root = connection.setup().roots.get(screen).ok_or("no screen")?.root;
    let owner = connection.generate_id()?;
    // A window that is never shown: a selection has to belong to one
    let (class, look) = (WindowClass::INPUT_ONLY, CreateWindowAux::new());
    connection.create_window(0, owner, root, 0, 0, 1, 1, 0, class, x11rb::COPY_FROM_PARENT, &look)?.check()?;
    connection.set_selection_owner(owner, atoms.CLIPBOARD, x11rb::CURRENT_TIME)?.check()?;
    // The server does not say when it refuses
    if connection.get_selection_owner(atoms.CLIPBOARD)?.reply()?.owner != owner {
        return Err("refused".into());
    }
    let text = text.to_owned();
    // Hands the text out until another program copies, or this one copies again
    std::thread::Builder::new()
        .name("clipboard".into())
        .spawn(move || serve(&connection, &atoms, &text).map_err(drop))?;
    Ok(())
}

fn serve(connection: &RustConnection, atoms: &Atoms, text: &str) -> std::result::Result<(), Failure> {
    loop {
        match connection.wait_for_event()? {
            // A program that is gone already does not end the others' turn
            Event::SelectionRequest(request) => drop(answer(connection, atoms, text, &request)),
            // Someone else has the clipboard now
            Event::SelectionClear(_) => return Ok(()),
            _ => {}
        }
    }
}

/// Writes what was asked for into the window that asked, and tells it so.
fn answer(
    connection: &RustConnection,
    atoms: &Atoms,
    text: &str,
    request: &SelectionRequestEvent,
) -> std::result::Result<(), Failure> {
    // Old programs name no property and mean the target
    let place = if request.property == x11rb::NONE { request.target } else { request.property };
    let window: Window = request.requestor;
    // First the question which forms there are, then the text in one of them
    let is_known = if request.target == atoms.TARGETS {
        let known = [atoms.TARGETS, atoms.UTF8_STRING, atoms.PLAIN];
        connection.change_property32(PropMode::REPLACE, window, place, AtomEnum::ATOM, &known)?;
        true
    } else if [atoms.UTF8_STRING, atoms.PLAIN].contains(&request.target) {
        connection.change_property8(PropMode::REPLACE, window, place, request.target, text.as_bytes())?;
        true
    } else {
        false
    };
    // Without a property the answer means "not in this form"
    let property = if is_known { place } else { x11rb::NONE };
    let told = SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: request.time,
        requestor: window,
        selection: request.selection,
        target: request.target,
        property,
    };
    connection.send_event(false, window, EventMask::NO_EVENT, told)?;
    Ok(connection.flush()?)
}
