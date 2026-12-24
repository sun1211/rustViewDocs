//! One running app: the first launch owns a named pipe, and a later one writes its arguments into it.

use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_INBOUND,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows::core::{HSTRING, Result as WinResult};

use super::failed;
use crate::{ArgsListener, InstanceRole, Result, SingleInstance};

/// More than any command line of Windows (32,767 characters) needs as JSON.
const MAX_MESSAGE_BYTES: u64 = 1024 * 1024;
/// How long a later launch tries to reach the first one, which can be busy with another launch.
const PATIENCE: Duration = Duration::from_secs(5);
const PAUSE: Duration = Duration::from_millis(20);

/// Holds for all launches with the same data folder, so it is one app for each user.
pub struct PipeSingleInstance {
    name: String,
}

impl PipeSingleInstance {
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        // Windows does not tell upper from lower case in a path
        let folder = data_dir.to_string_lossy().to_lowercase();
        let mut name = String::from(r"\\.\pipe\ViewDocs-");
        // Hashed: every program can list the names of pipes, and the folder names the user
        for byte in Sha256::digest(folder.as_bytes()).iter().take(16) {
            write!(name, "{byte:02x}").ok();
        }
        Self { name }
    }
}

impl SingleInstance for PipeSingleInstance {
    fn acquire(&self, args: &[String], on_args: ArgsListener) -> Result<InstanceRole> {
        match Pipe::new(&self.name, FILE_FLAG_FIRST_PIPE_INSTANCE) {
            Ok(pipe) => {
                let name = self.name.clone();
                // Sleeps until a launch comes, and ends with the app
                std::thread::Builder::new()
                    .name("single-instance".into())
                    .spawn(move || serve(&name, pipe, &on_args))
                    .map_err(|_| failed("single-instance"))?;
                Ok(InstanceRole::Primary)
            }
            // Someone has the pipe already
            Err(error) if error.code() == ERROR_ACCESS_DENIED.to_hresult() => {
                hand_over(&self.name, args).map_err(|_| failed("single-instance"))?;
                Ok(InstanceRole::Secondary)
            }
            Err(_) => Err(failed("single-instance")),
        }
    }
}

/// One end for one launch to connect to.
struct Pipe(OwnedHandle);

impl Pipe {
    /// Only the same user can write to it, and nobody over the network.
    fn new(name: &str, first: FILE_FLAGS_AND_ATTRIBUTES) -> WinResult<Self> {
        let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let (open, name) = (PIPE_ACCESS_INBOUND | first, HSTRING::from(name));
        // SAFETY: the name ends with a zero, and no attributes are the default: writing for this user only
        let handle = unsafe { CreateNamedPipeW(&name, open, mode, PIPE_UNLIMITED_INSTANCES, 0, 4096, 0, None) };
        if handle.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        // SAFETY: a new handle that only this value owns
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(handle.0) }))
    }

    /// Waits for a launch, and says whether one came.
    fn wait(&self) -> bool {
        // SAFETY: the handle is open, and this call blocks: there is nothing to keep alive meanwhile
        match unsafe { ConnectNamedPipe(HANDLE(self.0.as_raw_handle()), None) } {
            Ok(()) => true,
            // A launch can be quicker than this call, and even be gone already: what it wrote is still in the pipe
            Err(error) => [ERROR_PIPE_CONNECTED, ERROR_NO_DATA].iter().any(|code| error.code() == code.to_hresult()),
        }
    }

    /// What the launch sends until it closes its end.
    fn read(self) -> Option<Vec<String>> {
        let mut message = Vec::new();
        // The limit cuts the text, which is then no list any more
        File::from(self.0).take(MAX_MESSAGE_BYTES).read_to_end(&mut message).ok()?;
        serde_json::from_slice(&message).ok()
    }
}

fn serve(name: &str, first: Pipe, on_args: &ArgsListener) {
    let mut pipe = first;
    loop {
        let is_connected = pipe.wait();
        // The next end comes before this one closes: with none at all, a launch would take itself for the first
        let next = Pipe::new(name, FILE_FLAGS_AND_ATTRIBUTES(0));
        if is_connected && let Some(args) = pipe.read() {
            on_args(args);
        }
        // Without an end nobody can connect: later launches then open their own window
        let Ok(next) = next else { return };
        pipe = next;
    }
}

fn hand_over(name: &str, args: &[String]) -> std::io::Result<()> {
    let mut pipe = connect(name)?;
    let mut server = 0;
    // The user is with this launch, and Windows lets only it pass that on: the first window may then come to the front
    // SAFETY: the pipe is open, and `server` is written before it is read
    unsafe {
        if GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &raw mut server).is_ok() {
            AllowSetForegroundWindow(server).ok();
        }
    }
    pipe.write_all(&serde_json::to_vec(args)?)
}

fn connect(name: &str) -> std::io::Result<File> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        match OpenOptions::new().write(true).open(name) {
            // Between two launches there can be no free end for a moment
            Err(error) if is_between(&error) && Instant::now() < deadline => std::thread::sleep(PAUSE),
            // Connected, too late, or an error that waiting does not mend
            result => return result,
        }
    }
}

fn is_between(error: &std::io::Error) -> bool {
    error.kind() == ErrorKind::NotFound || error.raw_os_error() == Some(ERROR_PIPE_BUSY.0.cast_signed())
}
