//! A child process that ends with the app, also when the app is killed.

use std::io::Result;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::mpsc::channel;

use nix::libc;

use crate::native::engine_host::wait_without_reaping;

/// Starts `command` so that the system kills it when this process ends.
pub fn spawn_bound(mut command: Command) -> Result<Child> {
    let parent = std::process::id();
    // SAFETY: between fork and exec only these two system calls run, and neither allocates nor locks
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            // The app may have ended before the line above: then no signal will ever come
            if libc::getppid().cast_unsigned() == parent { Ok(()) } else { Err(os_error(libc::ECANCELED)) }
        });
    }
    let (send, started) = channel();
    // Why a thread: the signal comes when the *thread* that started the child ends, so this one stays as long as the child
    std::thread::Builder::new().name("engine-keeper".into()).spawn(move || {
        let child = command.spawn();
        let id = child.as_ref().map(Child::id).ok();
        send.send(child).ok();
        id.into_iter().for_each(wait_without_reaping);
    })?;
    // The thread always answers before it waits
    started.recv().map_err(std::io::Error::other)?
}

fn os_error(code: i32) -> std::io::Error {
    std::io::Error::from_raw_os_error(code)
}
