//! The parent side: spawn the child, send requests, wait with a deadline, kill, and decide about restarts.

use std::io::BufWriter;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::frame::{self, Frame};

/// `$SRC` `main/restart-policy.ts`: exits further apart than this are not one crash loop.
pub const RESTART_WINDOW: Duration = Duration::from_secs(60);
/// `$SRC`: waits before the first, second and third restart within the window.
pub const RESTART_DELAYS: [Duration; 3] = [Duration::ZERO, Duration::from_millis(500), Duration::from_secs(2)];

/// The delay before the next start, or `None` to stay down. `history` holds the exits before this one.
pub fn next_restart(history: &[Instant], now: Instant) -> Option<Duration> {
    let recent = history.iter().filter(|t| now.duration_since(**t) < RESTART_WINDOW).count();
    RESTART_DELAYS.get(recent).copied()
}

/// Why a request got no answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The pipe closed: the child is gone
    Exited,
    /// Nothing arrived before the deadline: the child is still there
    Deadline,
}

/// A running engine child.
pub struct Engine {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    responses: mpsc::Receiver<Frame>,
    next_id: u32,
}

impl Engine {
    /// Starts this executable as `--engine-host`, with a thread that reads its frames.
    pub fn spawn() -> std::io::Result<Self> {
        let mut child = Command::new(std::env::current_exe()?)
            .arg("--engine-host")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // The child's panic message would interleave with the measurements
            .stderr(Stdio::null())
            .spawn()?;
        let missing = || std::io::Error::other("child has no pipe");
        let stdin = BufWriter::new(child.stdin.take().ok_or_else(missing)?);
        let mut stdout = child.stdout.take().ok_or_else(missing)?;
        let (send, responses) = mpsc::channel();
        // Reading on its own thread is what makes a deadline possible; the thread ends with the pipe
        std::thread::spawn(move || {
            while let Ok(response) = frame::read(&mut stdout) {
                if send.send(response).is_err() {
                    break;
                }
            }
        });
        Ok(Self { child, stdin, responses, next_id: 0 })
    }

    /// Sends a request and returns its id; a write to a dead child is `Exited`.
    pub fn send(&mut self, kind: u8, body: &[u8]) -> Result<u32, Failure> {
        self.next_id += 1;
        frame::write(&mut self.stdin, kind, self.next_id, body).map_err(|_| Failure::Exited)?;
        Ok(self.next_id)
    }

    /// Asks the child to stop working on `id`.
    pub fn cancel(&mut self, id: u32) -> Result<(), Failure> {
        frame::write(&mut self.stdin, frame::CANCEL, id, &[]).map_err(|_| Failure::Exited)
    }

    /// Waits for the next response.
    pub fn receive(&mut self, deadline: Duration) -> Result<Frame, Failure> {
        self.responses.recv_timeout(deadline).map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => Failure::Deadline,
            mpsc::RecvTimeoutError::Disconnected => Failure::Exited,
        })
    }

    /// Kills the child and reaps it, so no zombie stays behind.
    pub fn kill(&mut self) -> std::io::Result<std::process::ExitStatus> {
        self.child.kill()?;
        self.child.wait()
    }

    /// Waits for a child that is ending on its own.
    pub fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        self.child.wait()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // A dropped engine must never leave a process: kill is harmless on one that already exited
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

/// Variant B: copies the pixels out of the mapped file into an owned buffer, as the pipe variant delivers them.
#[allow(unsafe_code)]
pub fn read_mapped(path: &[u8]) -> std::io::Result<Vec<u8>> {
    let file = std::fs::File::open(String::from_utf8_lossy(path).as_ref())?;
    // SAFETY: the child finished writing before it sent the path, and writes again only on our next request
    let map = unsafe { memmap2::Mmap::map(&file)? };
    Ok(map.to_vec())
}
