//! One running app: the first launch owns a socket, and a later one writes its arguments into it.

use std::fmt::Write as _;
use std::io::{ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsFd;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::path::Path;
use std::time::Duration;

use nix::libc;
use sha2::{Digest, Sha256};

use super::failed;
use crate::{ArgsListener, InstanceRole, Result, SingleInstance};

/// More than any command line of Linux (2 MiB) needs as JSON, where a byte can become six.
const MAX_MESSAGE_BYTES: u64 = 16 * 1024 * 1024;
/// How long a later launch waits for the first one, which can be busy with another launch.
const PATIENCE: Duration = Duration::from_secs(5);
/// Said by the first app once it has the arguments.
const HEARD: u8 = 1;

/// Holds for all launches with the same data folder, so it is one app for each user.
pub struct SocketSingleInstance {
    name: String,
}

impl SocketSingleInstance {
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        let mut name = String::from("ViewDocs-");
        // Hashed: every program can list the names of sockets, and the folder names the user
        for byte in Sha256::digest(data_dir.as_os_str().as_bytes()).iter().take(16) {
            write!(name, "{byte:02x}").ok();
        }
        Self { name }
    }
}

impl SingleInstance for SocketSingleInstance {
    fn acquire(&self, args: &[String], on_args: ArgsListener) -> Result<InstanceRole> {
        // A name without a file: the system frees it when the app ends, also after a crash
        let name = SocketAddr::from_abstract_name(&self.name).map_err(|_| failed("single-instance"))?;
        match UnixListener::bind_addr(&name) {
            Ok(socket) => {
                // Sleeps until a launch comes, and ends with the app. An error that stays would keep it busy, so it is the
                // end: the name is free then, and later launches open their own window
                let serve = move || socket.incoming().map_while(std::io::Result::ok).filter_map(hear).for_each(on_args);
                std::thread::Builder::new()
                    .name("single-instance".into())
                    .spawn(serve)
                    .map_err(|_| failed("single-instance"))?;
                Ok(InstanceRole::Primary)
            }
            // Someone has the name already
            Err(error) if error.kind() == ErrorKind::AddrInUse => {
                hand_over(&name, args).map_err(|_| failed("single-instance"))?;
                Ok(InstanceRole::Secondary)
            }
            Err(_) => Err(failed("single-instance")),
        }
    }
}

/// What a launch sends until it closes its half.
fn hear(mut launch: UnixStream) -> Option<Vec<String>> {
    check_user(&launch).ok()?;
    // One that hangs must not keep the others waiting for ever
    launch.set_read_timeout(Some(PATIENCE)).ok()?;
    let mut message = Vec::new();
    // The limit cuts the text, which is then no list any more
    (&mut launch).take(MAX_MESSAGE_BYTES).read_to_end(&mut message).ok()?;
    let args = serde_json::from_slice(&message).ok()?;
    // One that has given up meanwhile shows the files itself
    launch.write_all(&[HEARD]).ok()?;
    Some(args)
}

fn hand_over(name: &SocketAddr, args: &[String]) -> std::io::Result<()> {
    let mut app = UnixStream::connect_addr(name)?;
    // The arguments name files, so they go to no other user
    check_user(&app)?;
    app.set_write_timeout(Some(PATIENCE))?;
    app.set_read_timeout(Some(PATIENCE))?;
    app.write_all(&serde_json::to_vec(args)?)?;
    // The end of the message; the other half waits for the answer
    app.shutdown(Shutdown::Write)?;
    app.read_exact(&mut [0])
}

/// Such names have no owner and no rights: whoever is at the other end has to be this user.
fn check_user(stream: &UnixStream) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let mut peer = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut size = libc::socklen_t::try_from(size_of_val(&peer)).unwrap_or_default();
    // SAFETY: `peer` is writable and as large as `size` says; the socket is open
    let asked = unsafe {
        let target = (&raw mut peer).cast();
        libc::getsockopt(stream.as_fd().as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, target, &raw mut size)
    };
    if asked != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: takes nothing and cannot fail
    let own = unsafe { libc::geteuid() };
    if peer.uid == own { Ok(()) } else { Err(ErrorKind::PermissionDenied.into()) }
}
