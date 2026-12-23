//! Length-prefixed frames, little endian: `[u32 body length][u8 kind][u32 request id][body]`.

use std::io::{Error, ErrorKind, Read, Result, Write};

/// Largest body either side accepts: the largest bitmap (16384 × 16384 RGBA) with room for its description. A file of
/// 512 MiB, the hard limit, is smaller.
pub const MAX_FRAME_BYTES: usize = (1024 + 16) * 1024 * 1024;
/// A body this large is allocated at once; a larger one grows as its bytes arrive, so a length alone cannot claim it.
const EAGER_BYTES: usize = 32 * 1024 * 1024;
const HEAD_BYTES: usize = 9;

/// What a frame is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameKind {
    /// App to engine: do something, answer with the same id.
    Request,
    /// App to engine: stop the request with this id. No body, no answer of its own.
    Cancel,
    /// Engine to app: the one answer of a request.
    Response,
}

impl FrameKind {
    fn code(self) -> u8 {
        match self {
            // Never 0: a stream of zeros is no frame
            Self::Request => 1,
            Self::Cancel => 2,
            Self::Response => 3,
        }
    }

    fn of(code: u8) -> Option<Self> {
        [Self::Request, Self::Cancel, Self::Response].into_iter().find(|kind| kind.code() == code)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: FrameKind,
    pub id: u32,
    pub body: Vec<u8>,
}

/// Writes one frame, its body given in parts so that pixels are not copied, and flushes it.
pub fn write_frame(out: &mut impl Write, kind: FrameKind, id: u32, body: &[&[u8]]) -> Result<()> {
    let length: usize = body.iter().map(|part| part.len()).sum();
    // The other side would refuse it and end the connection: refuse it here, with nothing written yet
    let too_large = || Error::new(ErrorKind::InvalidInput, "frame too large");
    let length = u32::try_from(length).ok().filter(|_| length <= MAX_FRAME_BYTES).ok_or_else(too_large)?;
    let mut head = [0u8; HEAD_BYTES];
    head[..4].copy_from_slice(&length.to_le_bytes());
    head[4] = kind.code();
    head[5..].copy_from_slice(&id.to_le_bytes());
    out.write_all(&head)?;
    for part in body {
        out.write_all(part)?;
    }
    // The other side waits for this frame
    out.flush()
}

/// Reads one frame. `UnexpectedEof` = the other side is gone; `InvalidData` = it does not speak this protocol, and
/// nothing after it can be trusted.
pub fn read_frame(input: &mut impl Read) -> Result<Frame> {
    let mut head = [0u8; HEAD_BYTES];
    input.read_exact(&mut head)?;
    let [l0, l1, l2, l3, code, i0, i1, i2, i3] = head;
    let length = u32::from_le_bytes([l0, l1, l2, l3]) as usize;
    // Checked before anything is allocated for it
    if length > MAX_FRAME_BYTES {
        return Err(Error::new(ErrorKind::InvalidData, "frame too large"));
    }
    let kind = FrameKind::of(code).ok_or_else(|| Error::new(ErrorKind::InvalidData, "unknown frame kind"))?;
    let mut body = Vec::with_capacity(length.min(EAGER_BYTES));
    // A stream that ends inside a body is an end like any other
    if input.by_ref().take(length as u64).read_to_end(&mut body)? < length {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    Ok(Frame { kind, id: u32::from_le_bytes([i0, i1, i2, i3]), body })
}
