//! `EngineHost`: the echo channel, exits and kill over both; real processes for the native host.

// The process checks at the end use Unix tools (`ps`, `kill`)
#[cfg(unix)]
use std::io::{BufRead, BufReader};
use std::io::{Read, Write};
use std::path::PathBuf;
#[cfg(unix)]
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use vd_contracts::EngineError;
use vd_platform::fake::FakeEngineHost;
use vd_platform::native::{ENGINE_HOST_ARG, ProcessEngineHost};
use vd_platform::{EngineChild, EngineExit, EngineHost};

const STUB: &str = env!("CARGO_BIN_EXE_vd-platform-engine-stub");
const WAIT: Duration = Duration::from_secs(20);

fn native() -> ProcessEngineHost {
    ProcessEngineHost::new(PathBuf::from(STUB), vec![ENGINE_HOST_ARG.into()])
}

fn spawn(host: &dyn EngineHost) -> (EngineChild, Receiver<EngineExit>) {
    let (send, exits) = channel();
    let child = host.spawn(Box::new(move |exit| send.send(exit).unwrap())).unwrap();
    (child, exits)
}

/// Sends `bytes` and reads the same number back.
fn exchange(child: &mut EngineChild, bytes: &[u8]) -> Vec<u8> {
    child.to_engine.write_all(bytes).unwrap();
    child.to_engine.flush().unwrap();
    // read_exact waits for all of it
    let mut answer = vec![0; bytes.len()];
    child.from_engine.read_exact(&mut answer).unwrap();
    answer
}

/// The one exit; the listener is then gone, so it cannot be told twice.
fn only_exit(exits: &Receiver<EngineExit>) -> EngineExit {
    let exit = exits.recv_timeout(WAIT).unwrap();
    assert_eq!(exits.recv_timeout(WAIT), Err(RecvTimeoutError::Disconnected));
    exit
}

fn talks_and_exits_when_its_input_closes(host: &dyn EngineHost) {
    let (mut child, exits) = spawn(host);
    assert_eq!(exchange(&mut child, b"hello"), b"hello");
    assert_eq!(exchange(&mut child, &[0, 255, 10]), [0, 255, 10]);
    assert!(exits.try_recv().is_err(), "it is still running");
    // Closing the input is the polite way to stop an engine
    drop(child.to_engine);
    // The bounded wait comes first: a host that does not exit must fail here, not block the read below
    assert_eq!(only_exit(&exits), EngineExit::Code(0));
    let mut rest = Vec::new();
    child.from_engine.read_to_end(&mut rest).unwrap();
    assert!(rest.is_empty());
    // Killing an engine that already ended is harmless
    assert_eq!(child.process.kill(), Ok(()));
}

fn can_be_killed(host: &dyn EngineHost) {
    let (mut child, exits) = spawn(host);
    exchange(&mut child, b"x");
    // Twice: the second finds it already ended
    assert_eq!(child.process.kill(), Ok(()));
    assert_eq!(child.process.kill(), Ok(()));
    assert_eq!(only_exit(&exits), EngineExit::Killed);
    let mut rest = Vec::new();
    child.from_engine.read_to_end(&mut rest).unwrap();
    assert!(rest.is_empty());
    // A request to a dead engine fails at the pipe
    let written = child.to_engine.write_all(b"y").and_then(|()| child.to_engine.flush());
    assert_eq!(written.unwrap_err().kind(), std::io::ErrorKind::BrokenPipe);
}

fn is_killed_when_dropped(host: &dyn EngineHost) {
    let (mut child, exits) = spawn(host);
    exchange(&mut child, b"x");
    // The pipes stay open, so only the drop can end it
    drop(child.process);
    assert_eq!(only_exit(&exits), EngineExit::Killed);
}

#[test]
fn the_fake_talks_and_exits_when_its_input_closes() {
    talks_and_exits_when_its_input_closes(&FakeEngineHost::default());
}

#[test]
fn the_native_engine_talks_and_exits_when_its_input_closes() {
    talks_and_exits_when_its_input_closes(&native());
}

#[test]
fn the_fake_can_be_killed() {
    let host = FakeEngineHost::default();
    can_be_killed(&host);
    assert_eq!((host.spawned(), host.killed()), (1, vec![1, 1]));
}

#[test]
fn the_native_engine_can_be_killed() {
    can_be_killed(&native());
}

#[test]
fn the_fake_is_killed_when_dropped() {
    is_killed_when_dropped(&FakeEngineHost::default());
}

#[test]
fn the_native_engine_is_killed_when_dropped() {
    is_killed_when_dropped(&native());
}

#[test]
fn a_crash_code_reaches_the_exit_listener() {
    // A crash of the fake
    let fake = FakeEngineHost::default();
    let (child, exits) = spawn(&fake);
    fake.exit(child.process.id(), 101);
    assert_eq!(only_exit(&exits), EngineExit::Code(101));

    // A real process that ends with that code
    let args = vec![ENGINE_HOST_ARG.into(), "--exit-code".into(), "101".into()];
    let (child, exits) = spawn(&ProcessEngineHost::new(PathBuf::from(STUB), args));
    drop(child.to_engine);
    assert_eq!(only_exit(&exits), EngineExit::Code(101));
}

#[test]
fn a_missing_engine_program_is_unavailable() {
    let host = ProcessEngineHost::new(PathBuf::from("/nonexistent/viewdocs"), Vec::new());
    let error = host.spawn(Box::new(|_| {})).map(|_| ()).unwrap_err();
    assert_eq!(error, EngineError::EngineUnavailable { engine: "engine-host".into() });
}

/// The process state from `ps`; `None` when it is gone or only waits to be reaped.
#[cfg(unix)]
fn running(pid: u32) -> Option<String> {
    let output = Command::new("ps").args(["-o", "stat=,args=", "-p", &pid.to_string()]).output().unwrap();
    let line = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Some(line).filter(|l| !l.is_empty() && !l.starts_with('Z'))
}

#[cfg(unix)]
#[test]
fn killing_the_parent_leaves_no_engine_child() {
    use std::os::unix::process::ExitStatusExt;

    let mut parent = Command::new(STUB).arg("--parent").stdout(Stdio::piped()).spawn().unwrap();
    // The parent prints the child's pid once the child has answered it
    let mut line = String::new();
    BufReader::new(parent.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let pid: u32 = line.trim().parse().unwrap();
    let before = running(pid).expect("the engine child runs");
    assert!(before.ends_with("--engine-host"), "{before}");

    // SIGKILL: the parent gets no chance to clean up
    parent.kill().unwrap();
    assert_eq!(parent.wait().unwrap().signal(), Some(9));

    let deadline = Instant::now() + WAIT;
    while running(pid).is_some() {
        if Instant::now() > deadline {
            // It is ours (a grandchild); do not leave it behind
            Command::new("kill").args(["-9", &pid.to_string()]).status().unwrap();
            panic!("the engine child outlived its parent");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
