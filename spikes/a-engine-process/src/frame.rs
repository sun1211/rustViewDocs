//! Length-prefixed frames: `[u32 body length][u8 kind][u32 request id][body]`, little endian.

use std::io::{Read, Write};

/// Largest frame either side accepts: a length read from the pipe is checked before anything is allocated.
pub const MAX_BODY: usize = 64 * 1024 * 1024;

/// Parent to child.
pub const ECHO: u8 = 1;
pub const RENDER_PIPE: u8 = 2;
pub const RENDER_MAP: u8 = 3;
pub const SPIN: u8 = 4;
pub const PANIC: u8 = 5;
pub const ABORT: u8 = 6;
pub const CANCEL: u8 = 7;
pub const WAIT_CANCEL: u8 = 8;
/// Child to parent.
pub const RESPONSE: u8 = 100;
pub const CANCELLED: u8 = 101;

/// One frame.
pub struct Frame {
    pub kind: u8,
    pub id: u32,
    pub body: Vec<u8>,
}

/// Writes one frame and flushes, so the other side sees it at once.
pub fn write(out: &mut impl Write, kind: u8, id: u32, body: &[u8]) -> std::io::Result<()> {
    let mut head = [0u8; 9];
    // The header is built in one buffer: one write for it, one for the body
    head[..4].copy_from_slice(&(body.len() as u32).to_le_bytes());
    head[4] = kind;
    head[5..].copy_from_slice(&id.to_le_bytes());
    out.write_all(&head)?;
    out.write_all(body)?;
    out.flush()
}

/// Reads one frame; end of stream is an error of kind `UnexpectedEof`.
pub fn read(input: &mut impl Read) -> std::io::Result<Frame> {
    let mut head = [0u8; 9];
    input.read_exact(&mut head)?;
    let length = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
    // A damaged or hostile length must not become an allocation
    if length > MAX_BODY {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("frame of {length} bytes")));
    }
    let mut body = vec![0u8; length];
    input.read_exact(&mut body)?;
    Ok(Frame { kind: head[4], id: u32::from_le_bytes([head[5], head[6], head[7], head[8]]), body })
}
