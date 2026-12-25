//! The default browser and the player of a file type, through `xdg-open` (`$SRC` `shell.openExternal`, which uses it too).

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};

use vd_contracts::EngineError;

use super::{PATIENCE, failed};
use crate::{LinkLauncher, Result};

/// The only starts of a link that are opened. Why again after core's policy: `xdg-open` would open any file.
const SCHEMES: [&str; 3] = ["http://", "https://", "mailto:"];

#[derive(Clone, Copy, Debug, Default)]
pub struct XdgLinkLauncher;

impl LinkLauncher for XdgLinkLauncher {
    fn open(&self, url: &str) -> Result<()> {
        // `xdg-open` would open a file or start a program too
        let start = url.to_ascii_lowercase();
        if !SCHEMES.iter().any(|scheme| start.starts_with(scheme)) {
            return Err(EngineError::Validation { field: "url".into() });
        }
        xdg_open(url.as_ref(), "links")
    }
}

/// Opens a copy that `TempMediaPlayer` has named; its ending is always that of audio or video.
pub fn open_file(path: &Path) -> Result<()> {
    xdg_open(path.as_os_str(), "media")
}

/// Hands `target` over as one argument: no shell reads it.
fn xdg_open(target: &OsStr, service: &str) -> Result<()> {
    // What the browser prints is not ours to keep
    let mut command = Command::new("xdg-open");
    command.arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(|_| failed(service))?;
    let (send, ended) = channel();
    // On its own thread, which also reaps it
    std::thread::spawn(move || send.send(child.wait().is_ok_and(|status| status.success())));
    match ended.recv_timeout(PATIENCE) {
        // On some desktops it stays as long as the browser it has started: then it has worked
        Ok(true) | Err(RecvTimeoutError::Timeout) => Ok(()),
        // It says so when there is no program for the target
        _ => Err(failed(service)),
    }
}
