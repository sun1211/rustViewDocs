//! An engine "process" in memory that sends back every byte it is sent.

use std::collections::VecDeque;
use std::io::{Error, ErrorKind, Read, Write};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use super::lock;
use crate::{EngineChild, EngineExit, EngineHost, EngineProcess, ExitListener, Result};

/// One fake child: its input end while it runs, and who to tell when it ends.
struct State {
    input: Option<Sender<Vec<u8>>>,
    on_exit: Option<ExitListener>,
}

/// Ends a child once: the output closes and the listener hears how it ended.
fn end(state: &Mutex<State>, exit: EngineExit) {
    todo!()
}

#[derive(Default)]
pub struct FakeEngineHost {
    children: Mutex<Vec<Arc<Mutex<State>>>>,
    killed: Arc<Mutex<Vec<u32>>>,
}

impl FakeEngineHost {
    /// How many engines were started; ids are 1, 2, …
    pub fn spawned(&self) -> usize {
        todo!()
    }

    /// The ids `kill` was called for, in order.
    pub fn killed(&self) -> Vec<u32> {
        todo!()
    }

    /// The engine `id` ends on its own with `code`, as a crash does.
    pub fn exit(&self, id: u32, code: i32) {
        todo!()
    }
}

impl EngineHost for FakeEngineHost {
    fn spawn(&self, on_exit: ExitListener) -> Result<EngineChild> {
        todo!()
    }
}

struct Input {
    state: Arc<Mutex<State>>,
}

impl Write for Input {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        todo!()
    }

    fn flush(&mut self) -> std::io::Result<()> {
        todo!()
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        todo!()
    }
}

struct Output {
    receive: Receiver<Vec<u8>>,
    pending: VecDeque<u8>,
}

impl Read for Output {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        todo!()
    }
}

struct Process {
    state: Arc<Mutex<State>>,
    id: u32,
    killed: Arc<Mutex<Vec<u32>>>,
}

impl EngineProcess for Process {
    fn id(&self) -> u32 {
        todo!()
    }

    fn kill(&self) -> Result<()> {
        todo!()
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        todo!()
    }
}
