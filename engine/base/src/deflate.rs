//! Raw deflate as `fflate` reads it into a buffer of a given size, for ZIP parts and PNG data.

use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::{DecompressorOxide, TINFL_LZ_DICT_SIZE, decompress, inflate_flags};

/// Raw deflate into exactly `size` bytes. A stream that holds more is cut there, and a shorter one gives what it has,
/// as `fflate` does; a damaged or truncated one is an error.
pub(crate) fn inflate(data: &[u8], size: usize) -> Option<Vec<u8>> {
    // The buffer is the bound: nothing can grow past the declared size
    let mut out = vec![0; size];
    let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let (status, _, written) = decompress(&mut DecompressorOxide::new(), data, &mut out, 0, flags);
    match status {
        TINFLStatus::Done => out.truncate(written),
        // The declared size is smaller than the stream: the rest is dropped, but it still has to be a whole stream
        TINFLStatus::HasMoreOutput if stream_ends(data) => {}
        _ => return None,
    }
    Some(out)
}

/// A zlib stream into at most `size` bytes, as `fflate`'s `unzlibSync` into a given buffer: the header is checked, the
/// checksum is not.
#[must_use]
pub fn unzlib(data: &[u8], size: usize) -> Option<Vec<u8>> {
    let &[method, flags, ..] = data else { return None };
    // Deflate with a window of at most 32 KiB, a valid check field and no preset dictionary
    let checked = u16::from_be_bytes([method, flags]).is_multiple_of(31);
    if method & 15 != 8 || method >> 4 > 7 || !checked || flags & 32 != 0 {
        return None;
    }
    inflate(data.get(2..data.len().saturating_sub(4))?, size)
}

/// Whether `data` is a deflate stream that reaches its end. The output goes round a small window and is thrown away,
/// so memory stays fixed however much the stream expands.
fn stream_ends(data: &[u8]) -> bool {
    // A reference further back than the start is damage, and can only happen in the first 32 KiB of output: check
    // that stretch in a buffer that does not wrap
    let mut head = vec![0; TINFL_LZ_DICT_SIZE.saturating_mul(2)];
    let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let (status, ..) = decompress(&mut DecompressorOxide::new(), data, &mut head, 0, flags);
    if status != TINFLStatus::HasMoreOutput {
        return status == TINFLStatus::Done;
    }
    let mut window = vec![0; TINFL_LZ_DICT_SIZE];
    let mut state = DecompressorOxide::new();
    let (mut input, mut at) = (data, 0);
    // One window of output per round
    loop {
        let (status, used, written) = decompress(&mut state, input, &mut window, at, 0);
        input = input.get(used..).unwrap_or_default();
        // The next round starts where this one stopped, wrapping at the end of the window
        at = at.saturating_add(written) % TINFL_LZ_DICT_SIZE;
        if status != TINFLStatus::HasMoreOutput {
            return status == TINFLStatus::Done;
        }
    }
}
