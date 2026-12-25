//! The engine child is never left behind, and never ends too early.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Instant;

use vd_platform::EngineHost;
use vd_platform::native::{ENGINE_HOST_ARG, ProcessEngineHost};

use super::WAIT;

const STUB: &str = env!("CARGO_BIN_EXE_vd-platform-engine-stub");

/// Whether the process runs; one that only waits to be reaped does not.
fn is_running(pid: u32) -> bool {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    // The state is the letter after the name, which is in brackets
    stat.rsplit_once(") ").is_some_and(|(_, rest)| !rest.starts_with(['Z', 'X']))
}

#[test]
fn an_engine_that_ignores_the_end_of_its_input_dies_with_a_killed_app() {
    let mut parent = Command::new(STUB).arg("--parent-of-staying").stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(parent.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let engine: u32 = line.trim().parse().unwrap();
    assert!(is_running(engine));
    // The app gets no chance to clean up
    parent.kill().unwrap();
    parent.wait().unwrap();
    // Well below the minute the child would stay by itself
    let deadline = Instant::now() + WAIT;
    while is_running(engine) {
        assert!(Instant::now() < deadline, "the engine outlived the app");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn an_engine_outlives_the_thread_that_started_it() {
    let start = || {
        let host = ProcessEngineHost::new(PathBuf::from(STUB), vec![ENGINE_HOST_ARG.into()]);
        host.spawn(Box::new(|_| {})).unwrap()
    };
    // Linux tells the child that its "parent" is dead when only this thread has ended
    let mut child = std::thread::spawn(start).join().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    // It still lives and answers
    child.to_engine.write_all(b"x").unwrap();
    let mut answer = [0];
    child.from_engine.read_exact(&mut answer).unwrap();
    assert_eq!(&answer, b"x");
}
