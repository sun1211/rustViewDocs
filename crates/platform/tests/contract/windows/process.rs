//! The engine child: no console, and never left behind.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use vd_platform::EngineHost;
use vd_platform::native::{ENGINE_HOST_ARG, ProcessEngineHost};
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::System::Console::GetConsoleProcessList;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

use super::WAIT;

const STUB: &str = env!("CARGO_BIN_EXE_vd-platform-engine-stub");

#[test]
fn an_engine_that_ignores_the_end_of_its_input_dies_with_a_killed_app() {
    let mut parent = Command::new(STUB).arg("--parent-of-staying").stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(parent.stdout.take().unwrap()).read_line(&mut line).unwrap();
    // SAFETY: only a handle to wait with; opened while the parent lives, so the number is that of its child
    let child = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, line.trim().parse().unwrap()).unwrap() };
    // SAFETY: the handle is open
    assert_ne!(unsafe { WaitForSingleObject(child, 0) }, WAIT_OBJECT_0, "it runs");
    // The app gets no chance to clean up
    parent.kill().unwrap();
    parent.wait().unwrap();
    // Well below the minute the child would stay by itself
    // SAFETY: the handle is open until the next line
    let ended = unsafe { WaitForSingleObject(child, u32::try_from(WAIT.as_millis()).unwrap()) };
    // SAFETY: not used after this
    unsafe { CloseHandle(child).unwrap() };
    assert_eq!(ended, WAIT_OBJECT_0, "the engine outlived the app");
}

#[test]
fn the_engine_shares_no_console_with_the_app() {
    let host = ProcessEngineHost::new(PathBuf::from(STUB), vec![ENGINE_HOST_ARG.into()]);
    let mut child = host.spawn(Box::new(|_| {})).unwrap();
    // An answer means that the program runs, and has the console it will have
    child.to_engine.write_all(b"x").unwrap();
    child.from_engine.read_exact(&mut [0]).unwrap();
    // A program started the plain way, to know that this list shows children at all
    let mut plain =
        Command::new(STUB).arg(ENGINE_HOST_ARG).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    plain.stdin.as_ref().unwrap().write_all(b"x").unwrap();
    plain.stdout.as_mut().unwrap().read_exact(&mut [0]).unwrap();
    let mut ids = [0; 256];
    // SAFETY: the list is as long as the function is told
    let count = unsafe { GetConsoleProcessList(&mut ids) } as usize;
    let (id, plain_id) = (child.process.id(), plain.id());
    // Its input closes with it
    drop(plain.stdin.take());
    plain.wait().unwrap();
    // Without a console there is no list, and nothing to look at
    assert!(count == 0 || ids[..count].contains(&plain_id));
    assert!(!ids.contains(&id), "the engine has the console of the app");
}
