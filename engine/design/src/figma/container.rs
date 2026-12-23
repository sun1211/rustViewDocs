//! The container of a Figma `.fig` file: a zip holding `canvas.fig`, `meta.json` and `images/<hash>` members, or the
//! bare canvas. A canvas is a header and length-prefixed chunks (a kiwi schema, then a message), each zstd or deflate.
//! Chunks are inflated within a size cap, checked while they unpack; nothing is fetched or executed.
// Ported: $SRC packages/engine-ts/src/design/figma/container.ts
// Engine: $FIGCRAFT format (fig: Archive::open, chunks, inflate_within)

use std::io::Read;
use std::sync::{Arc, Mutex, PoisonError};

use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::{DecompressorOxide, TINFL_LZ_DICT_SIZE, decompress, inflate_flags};
use ruzstd::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};
use ruzstd::decoding::{BlockDecodingStrategy, DEFAULT_MAX_WINDOW_SIZE, FrameDecoder};
use vd_contracts::{CancelToken, EngineError, OpenLimits};
use vd_doc_rules::find::is_js_space;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_vector::json;

use super::kiwi::{KeepField, Value, decode_message, decode_schema_within, value_budget};

/// The magic of a design canvas; a `FigJam` whiteboard has `fig-jam.` and is not a design.
pub(crate) const FIG_MAGIC: &[u8] = b"fig-";
const JAM_MAGIC: &[u8] = b"fig-jam.";
/// Most chunks read from a canvas, and the largest a schema may inflate to.
const MAX_CHUNKS: usize = 16;
const MAX_SCHEMA: u64 = 16 * 1024 * 1024;
/// Longest image hash an `images/` member is looked up by.
const MAX_HASH: usize = 128;
/// The first four bytes of a zstd frame.
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];
/// Compressed bytes handed to the deflate decoder between two looks at the cancel token.
const DEFLATE_SLICE: usize = 64 * 1024;

fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.to_owned() }
}

fn too_large(total: u64, max: u64) -> EngineError {
    EngineError::Limit { limit: "maxPartBytes".into(), value: Some(total), max: Some(max) }
}

/// Where the canvas comes from: the input itself, or an archive that holds it.
pub(crate) enum Source {
    Bare(Vec<u8>),
    Zip(Box<OpcPackage>, usize),
}

/// What a `.fig` file holds.
pub(crate) struct FigFile {
    /// The document name from `meta.json`, when it has one.
    pub name: Option<String>,
    /// The decoded message, with the fields `keep` dropped left out.
    pub message: Value,
    package: Option<Mutex<Box<OpcPackage>>>,
}

impl FigFile {
    /// Image bytes by hash, from the archive's `images/` members.
    pub(crate) fn image(&self, hash: &str) -> Result<Option<Arc<[u8]>>, EngineError> {
        // A name that is not a plain hex hash is refused
        let plain = !hash.is_empty() && hash.len() <= MAX_HASH && hash.bytes().all(|b| b.is_ascii_hexdigit());
        let Some(package) = self.package.as_ref().filter(|_| plain) else { return Ok(None) };
        let member = format!("images/{}", hash.to_ascii_lowercase());
        package.lock().unwrap_or_else(PoisonError::into_inner).bytes(&member)
    }
}

/// The document name in `meta.json`; anything wrong with the member means no name.
fn meta_name(package: &mut OpcPackage) -> Option<String> {
    // A member that does not read or parse gives no name
    let text = package.text("meta.json").ok().flatten()?;
    let meta = json::parse(&text).ok()?;
    let name = meta.get("file_name")?.as_str()?.trim_matches(is_js_space);
    (!name.is_empty()).then(|| name.to_owned())
}

/// Appends a decoded piece; the total is checked against the cap before it is kept.
fn append(out: &mut Vec<u8>, piece: &[u8], max: u64) -> Result<(), EngineError> {
    // The cap holds while the output grows
    let total = (out.len() as u64).saturating_add(piece.len() as u64);
    if total > max {
        return Err(too_large(total, max));
    }
    out.extend_from_slice(piece);
    Ok(())
}

/// A whole raw deflate stream, one window at a time; `None` when it is damaged or stops early.
fn raw_inflate(data: &[u8], max: u64, cancel: &CancelToken) -> Result<Option<Vec<u8>>, EngineError> {
    // Nothing to read is nothing decoded, not an error
    if data.is_empty() {
        return Ok(Some(Vec::new()));
    }
    // The output is one buffer, grown a window at a time, so that a distance that reaches before its start is damage
    // Why: a ring window would fill such a match with zeros, where v1.0 refuses the chunk
    let mut state = DecompressorOxide::new();
    let (mut out, mut at) = (Vec::new(), 0usize);
    let mut slices = data.chunks(DEFLATE_SLICE).peekable();
    while let Some(mut slice) = slices.next() {
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        let more = if slices.peek().is_some() { inflate_flags::TINFL_FLAG_HAS_MORE_INPUT } else { 0 };
        let flags = more | inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
        // Drain the slice: each round fills at most the room of one more window
        loop {
            out.resize(at.saturating_add(TINFL_LZ_DICT_SIZE.saturating_sub(at % TINFL_LZ_DICT_SIZE)), 0);
            let (status, used, written) = decompress(&mut state, slice, &mut out, at, flags);
            at = at.saturating_add(written);
            // The cap holds while the output grows
            if at as u64 > max {
                return Err(too_large(at as u64, max));
            }
            slice = slice.get(used..).unwrap_or_default();
            match status {
                TINFLStatus::HasMoreOutput => {}
                TINFLStatus::NeedsMoreInput => break,
                // Bytes after the end of the stream are ignored
                TINFLStatus::Done => {
                    out.truncate(at);
                    return Ok(Some(out));
                }
                _ => return Ok(None),
            }
        }
    }
    Ok(None)
}

/// A zlib stream: the header is checked and dropped, the four checksum bytes are not read.
fn zlib_inflate(data: &[u8], max: u64, cancel: &CancelToken) -> Result<Option<Vec<u8>>, EngineError> {
    let &[method, flags, ref rest @ ..] = data else { return Ok(None) };
    // Deflate with a window of at most 32 KiB, a valid check field and no preset dictionary
    let checked = u16::from_be_bytes([method, flags]).is_multiple_of(31);
    if method & 15 != 8 || method >> 4 > 7 || !checked || flags & 32 != 0 {
        return Ok(None);
    }
    // The trailing checksum is left unread
    let Some(body) = rest.len().checked_sub(4).and_then(|n| rest.get(..n)) else { return Ok(None) };
    raw_inflate(body, max, cancel)
}

fn damaged_zstd() -> EngineError {
    corrupt("damaged zstd chunk")
}

/// Decodes the blocks of one zstd frame one at a time, so the cap holds while it unpacks.
fn zstd_blocks(
    decoder: &mut FrameDecoder,
    source: &mut &[u8],
    out: &mut Vec<u8>,
    max: u64,
    cancel: &CancelToken,
) -> Result<(), EngineError> {
    // One block a round, at most 128 KiB of output before the cap is looked at
    loop {
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        decoder.decode_blocks(&mut *source, BlockDecodingStrategy::UptoBlocks(1)).map_err(|_| damaged_zstd())?;
        // What the window no longer needs, or all of it once the frame has ended
        let mut piece = Vec::new();
        let ready = decoder.can_collect() as u64;
        std::io::Read::by_ref(decoder).take(ready).read_to_end(&mut piece).map_err(|_| damaged_zstd())?;
        append(out, &piece, max)?;
        if decoder.is_finished() && decoder.can_collect() == 0 {
            return Ok(());
        }
    }
}

/// All frames of a zstd chunk; skippable frames are passed over.
fn zstd_inflate(data: &[u8], max: u64, cancel: &CancelToken) -> Result<Vec<u8>, EngineError> {
    let mut decoder = FrameDecoder::new();
    // A single-segment frame's window is its whole content, so it may be as large as a part
    decoder.set_max_window_size(max.max(DEFAULT_MAX_WINDOW_SIZE));
    let (mut source, mut out) = (data, Vec::new());
    while !source.is_empty() {
        // Four bytes or fewer cannot hold a frame and a block
        if source.len() < 5 {
            return Err(damaged_zstd());
        }
        // A frame header: blocks follow, or a frame to pass over
        match decoder.reset(&mut source) {
            Ok(()) => zstd_blocks(&mut decoder, &mut source, &mut out, max, cancel)?,
            Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame { length, .. })) => {
                source = source.get(length as usize..).ok_or_else(damaged_zstd)?;
            }
            Err(FrameDecoderError::WindowSizeTooBig { requested, .. }) => return Err(too_large(requested, max)),
            Err(_) => return Err(damaged_zstd()),
        }
    }
    Ok(out)
}

/// Inflates one chunk (zstd by its magic number, else raw deflate, else zlib), refusing one that unpacks to more than
/// `max` bytes.
fn inflate_within(data: &[u8], max: u64, cancel: &CancelToken) -> Result<Vec<u8>, EngineError> {
    // The magic number names zstd
    if data.starts_with(&ZSTD_MAGIC) {
        return zstd_inflate(data, max, cancel);
    }
    // Raw deflate first, zlib when that does not decode
    if let Some(out) = raw_inflate(data, max, cancel)? {
        return Ok(out);
    }
    zlib_inflate(data, max, cancel)?.ok_or_else(|| corrupt("damaged deflate chunk"))
}

/// The length-prefixed chunks after the 12-byte header of a canvas.
fn chunks_of(canvas: &[u8]) -> Result<Vec<&[u8]>, EngineError> {
    if canvas.len() < 12 || !canvas.starts_with(FIG_MAGIC) {
        return Err(corrupt("canvas.fig has no header"));
    }
    // Every length is checked against what is left
    let cut = || corrupt("truncated chunk");
    let mut out = Vec::new();
    let mut pos = 12usize;
    // A length and its bytes, up to the end or the chunk cap
    while pos < canvas.len() && out.len() < MAX_CHUNKS {
        let start = pos.saturating_add(4);
        let len = canvas.get(pos..start).and_then(|b| <[u8; 4]>::try_from(b).ok()).ok_or_else(cut)?;
        let end = start.saturating_add(u32::from_le_bytes(len) as usize);
        out.push(canvas.get(start..end).ok_or_else(cut)?);
        pos = end;
    }
    Ok(out)
}

/// The decoded message of a canvas of a file of `file_len` bytes.
fn read_message(
    canvas: &[u8],
    file_len: usize,
    limits: &OpenLimits,
    keep: KeepField<'_>,
    cancel: &CancelToken,
) -> Result<Value, EngineError> {
    // A whiteboard is another product's file
    if canvas.starts_with(JAM_MAGIC) {
        return Err(EngineError::UnsupportedFormat { format: "FigJam whiteboard".into(), legacy: false });
    }
    // The schema chunk and the message chunk, each inflated within its cap
    let chunks = chunks_of(canvas)?;
    let &[schema_chunk, message_chunk, ..] = chunks.as_slice() else {
        return Err(corrupt("canvas.fig needs a schema and a message chunk"));
    };
    let schema = decode_schema_within(&inflate_within(schema_chunk, MAX_SCHEMA, cancel)?, cancel)?;
    let raw = inflate_within(message_chunk, limits.max_part_bytes, cancel)?;
    // The value budget follows the compressed size
    let budget = value_budget(canvas.len().min(file_len) as u64);
    decode_message(&schema, "Message", &raw, budget, Some(keep), cancel)
}

/// Reads a `.fig` file into its decoded message; `keep` drops message fields that are not needed.
pub(crate) fn read_fig_file(
    source: Source,
    limits: &OpenLimits,
    keep: KeepField<'_>,
    cancel: &CancelToken,
) -> Result<FigFile, EngineError> {
    // A bare canvas has no name and no images
    let (name, message, package) = match source {
        Source::Bare(canvas) => (None, read_message(&canvas, canvas.len(), limits, keep, cancel)?, None),
        // The archive's canvas, and the name in `meta.json`
        Source::Zip(mut package, file_len) => {
            let canvas = package.bytes("canvas.fig")?.ok_or_else(|| corrupt("no canvas.fig"))?;
            let name = meta_name(&mut package);
            let message = read_message(&canvas, file_len, limits, keep, cancel)?;
            (name, message, Some(Mutex::new(package)))
        }
    };
    Ok(FigFile { name, message, package })
}
