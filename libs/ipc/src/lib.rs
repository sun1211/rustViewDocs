//! L1: the channel between the app and the engine process (ARCHITECTURE §10): versioned length-prefixed frames,
//! typed messages with binary payload, a host that runs requests in order, and the client that waits for answers.
// Ported: $SRC packages/protocol/src (frames, methods, server, client, errors), with the engine's methods in place of
// the viewer's: the boundary moved from the UI to the engine

mod client;
mod frame;
mod message;
mod server;
mod validate;

pub use client::{CallTimes, Connection};
pub use frame::{Frame, FrameKind, MAX_FRAME_BYTES, read_frame, write_frame};
pub use message::{
    Answer, Blob, Call, EngineStats, OpenRequest, Opened, Request, Shape, WireCapabilities, WireError, WireFont,
    WirePassword, WireRect, decode_answer, decode_request, encode,
};
pub use server::{MAX_IN_FLIGHT, serve};
pub use validate::{MAX_INDEX, MAX_RESULTS, MAX_SCALE, MAX_TEXT, validate};

/// Version of the frames and the message set; both sides are the same binary, so a difference is a broken install.
pub const PROTOCOL_VERSION: u32 = 1;
