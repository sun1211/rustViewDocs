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
    // The listener runs outside the lock
    let on_exit = {
        let mut state = lock(state);
        state.input = None;
        state.on_exit.take()
    };
    // Taking the listener makes a second end silent
    if let Some(on_exit) = on_exit {
        on_exit(exit);
    }
}

#[derive(Default)]
pub struct FakeEngineHost {
    children: Mutex<Vec<Arc<Mutex<State>>>>,
    killed: Arc<Mutex<Vec<u32>>>,
}

impl FakeEngineHost {
    /// How many engines were started; ids are 1, 2, …
    pub fn spawned(&self) -> usize {
        lock(&self.children).len()
    }

    /// The ids `kill` was called for, in order.
    pub fn killed(&self) -> Vec<u32> {
        lock(&self.killed).clone()
    }

    /// The engine `id` ends on its own with `code`, as a crash does.
    pub fn exit(&self, id: u32, code: i32) {
        // Ids count from 1; an unknown one is ignored
        let child = lock(&self.children).get(id.wrapping_sub(1) as usize).cloned();
        if let Some(child) = child {
            end(&child, EngineExit::Code(code));
        }
    }
}

impl EngineHost for FakeEngineHost {
    fn spawn(&self, on_exit: ExitListener) -> Result<EngineChild> {
        // The input channel doubles as the echo: what goes in comes out
        let (send, receive) = channel();
        let state = Arc::new(Mutex::new(State { input: Some(send), on_exit: Some(on_exit) }));
        let mut children = lock(&self.children);
        children.push(state.clone());
        let id = children.len() as u32;
        // Ids are the position in the list, from 1
        Ok(EngineChild {
            to_engine: Box::new(Input { state: state.clone() }),
            from_engine: Box::new(Output { receive, pending: VecDeque::new() }),
            process: Box::new(Process { state, id, killed: self.killed.clone() }),
        })
    }
}

struct Input {
    state: Arc<Mutex<State>>,
}

impl Write for Input {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        // Writing to an ended engine is a broken pipe, as with a real child
        let state = lock(&self.state);
        let input = state.input.as_ref().ok_or_else(|| Error::from(ErrorKind::BrokenPipe))?;
        input.send(buffer.to_vec()).map_err(|_| Error::from(ErrorKind::BrokenPipe))?;
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        // The host exits at end of input (§9.1)
        end(&self.state, EngineExit::Code(0));
    }
}

struct Output {
    receive: Receiver<Vec<u8>>,
    pending: VecDeque<u8>,
}

impl Read for Output {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        // Wait for the next chunk; a closed channel is end of stream
        while self.pending.is_empty() {
            let Ok(chunk) = self.receive.recv() else { return Ok(0) };
            self.pending.extend(chunk);
        }
        self.pending.read(buffer)
    }
}

struct Process {
    state: Arc<Mutex<State>>,
    id: u32,
    killed: Arc<Mutex<Vec<u32>>>,
}

impl EngineProcess for Process {
    fn id(&self) -> u32 {
        self.id
    }

    fn kill(&self) -> Result<()> {
        lock(&self.killed).push(self.id);
        end(&self.state, EngineExit::Killed);
        Ok(())
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // Like the native host, a dropped engine does not stay
        end(&self.state, EngineExit::Killed);
    }
}
