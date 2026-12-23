//! Reading a `.vectorcraft` / `.drawcraft` file: optional gzip (with a size cap), the UTF-8 JSON, the header checks, the
//! images (base64 inline, or in the binary tail that follows the JSON in version 4), and the document model.
// Ported: $SRC packages/engine-ts/src/vector/read.ts
// Engine: $VECTORCRAFT format::{load_file, sniff, is_compressed, json_part}, stream.rs / unpack.rs

use std::collections::HashMap;
use std::sync::Arc;

use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};
use vd_contracts::{EngineError, OpenLimits};

use crate::json::{self, Json};
use crate::model::{VDocument, VImage};

/// Newest file version this reader understands.
pub const MAX_VERSION: f64 = 4.0;
/// Most bytes a compressed file may unpack to.
pub const MAX_UNPACKED: u64 = 256 * 1024 * 1024;
/// Most images one document may carry.
pub const MAX_IMAGES: usize = 20_000;
/// Longest marker (in bytes, NUL included) tried when looking for the start of the binary tail.
const MAX_MARKER: usize = 64;

pub(crate) fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.to_owned() }
}

/// True when the bytes start a gzip stream.
#[must_use]
pub fn is_gzip(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x1f, 0x8b])
}

/// The bytes of a gzip header as `fflate` measures it: fixed part, extra field, name, comment, header check.
fn header_length(d: &[u8]) -> Option<usize> {
    if !d.starts_with(&[0x1f, 0x8b, 8]) {
        return None;
    }
    let at = |i: usize| d.get(i).copied().unwrap_or(0);
    let flags = at(3);
    // Ten fixed bytes; a flagged extra field carries its own length
    let mut length = 10usize;
    if flags & 4 != 0 {
        length = length.saturating_add(usize::from(u16::from_le_bytes([at(10), at(11)]))).saturating_add(2);
    }
    // Name and comment end at a zero byte, or at the end of the data
    let mut strings = u8::from(flags & 8 != 0).saturating_add(u8::from(flags & 16 != 0));
    while strings > 0 {
        if at(length) == 0 {
            strings = strings.saturating_sub(1);
        }
        length = length.saturating_add(1);
    }
    // A header check adds two bytes
    Some(length.saturating_add(usize::from(flags & 2)))
}

/// Inflates one raw deflate stream onto `out`, which may not grow past `max`; returns the input bytes used.
fn inflate_member(data: &[u8], out: &mut Vec<u8>, max: usize) -> Result<usize, EngineError> {
    let start = out.len();
    let mut member: Vec<u8> = Vec::new();
    let mut state = DecompressorOxide::new();
    let (mut used, mut written) = (0usize, 0usize);
    // The buffer is this member's whole output, so a reference before its start is an error
    let room = max.saturating_sub(start).saturating_add(1);
    loop {
        // Grown by doubling, never past one byte over the cap
        if written == member.len() {
            let next = member.len().saturating_mul(2).clamp(64 * 1024, room.max(64 * 1024));
            member.resize(next, 0);
        }
        let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
        let input = data.get(used..).unwrap_or_default();
        let (status, read, more) = decompress(&mut state, input, &mut member, written, flags);
        used = used.saturating_add(read);
        written = written.saturating_add(more);
        // The cap is checked as output appears, before more is made
        let total = start.saturating_add(written);
        if total > max {
            return Err(EngineError::Limit {
                limit: "maxUnpackedBytes".into(),
                value: Some(total as u64),
                max: Some(max as u64),
            });
        }
        // A stream that stops early is damage
        match status {
            TINFLStatus::Done => break,
            TINFLStatus::HasMoreOutput => {}
            _ => return Err(corrupt("damaged compressed data")),
        }
    }
    member.truncate(written);
    out.append(&mut member);
    Ok(used)
}

/// Unpacks gzip data as `fflate`'s streaming `Gunzip` does (several members, the checksum unread), refusing output past
/// `max` bytes.
///
/// # Errors
/// [`EngineError::Limit`] for a decompression bomb, [`EngineError::CorruptDocument`] for damaged data.
pub fn gunzip_bounded(data: &[u8], max: u64) -> Result<Vec<u8>, EngineError> {
    let max = usize::try_from(max).unwrap_or(usize::MAX);
    let mut out = Vec::new();
    let mut rest = data;
    // One member a round; three bytes or fewer cannot start another
    while rest.len() > 3 {
        let length = header_length(rest).ok_or_else(|| corrupt("damaged compressed data"))?;
        let body = rest.get(length..).unwrap_or_default();
        if body.is_empty() {
            break;
        }
        let used = inflate_member(body, &mut out, max)?;
        // The checksum and size that follow are skipped unread
        rest = body.get(used.saturating_add(8)..).unwrap_or_default();
    }
    Ok(out)
}

/// Six bits of a base64 character (both alphabets), `None` for anything else.
fn sextet(c: u8) -> Option<u32> {
    // The standard alphabet
    Some(u32::from(match c {
        b'A'..=b'Z' => c.wrapping_sub(b'A'),
        b'a'..=b'z' => c.wrapping_sub(b'a').wrapping_add(26),
        b'0'..=b'9' => c.wrapping_sub(b'0').wrapping_add(52),
        // and the URL-safe one
        b'+' | b'-' => 62,
        b'/' | b'_' => 63,
        _ => return None,
    }))
}

/// Base64 to bytes: other characters are skipped, `=` ends the data. `None` when the text is too long for `max` bytes.
#[must_use]
pub fn base64_decode(s: &str, max: u64) -> Option<Vec<u8>> {
    // At most 3 bytes per 4 characters; the length is in UTF-16 units, as `$SRC` counts it
    let units = vd_engine_base::js::utf16_len(s) as u64;
    if units.saturating_mul(3) > max.saturating_add(3).saturating_mul(4) {
        return None;
    }
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        // Padding ends the data
        if c == b'=' {
            break;
        }
        let Some(v) = sextet(c) else { continue };
        acc = (acc << 6) | v;
        bits = bits.saturating_add(6);
        // A byte whenever eight bits are waiting
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits).wrapping_sub(1);
        }
    }
    Some(out)
}

/// Whether the data starts like its MIME type says; an unknown type accepts any.
fn looks_like_data(b: &[u8], mime: &str) -> bool {
    // Too short to tell
    if b.len() < 4 {
        return false;
    }
    // The first bytes each type starts with
    let magic: &[u8] = match mime {
        "image/png" => &[0x89, 0x50, 0x4e, 0x47],
        "image/jpeg" => &[0xff, 0xd8],
        "image/gif" => b"GIF",
        "image/bmp" => b"BM",
        "image/webp" => b"RIFF",
        "application/pdf" => b"%P",
        _ => &[],
    };
    b.starts_with(magic)
}

/// A blob entry `[offset, length]`, when well formed: whole numbers, offset not negative, length positive.
fn blob_ref(v: Option<&Json>) -> Option<(f64, f64)> {
    // Extra entries in the list are ignored
    match v.map_or(&[][..], Json::items) {
        [Json::Num(o), Json::Num(l), ..] if o.fract() == 0.0 && l.fract() == 0.0 && *o >= 0.0 && *l > 0.0 => {
            Some((*o, *l))
        }
        _ => None,
    }
}

/// The bytes of a tail entry, when it lies inside the file.
fn blob_at(bytes: &[u8], start: usize, (offset, length): (f64, f64)) -> Option<&[u8]> {
    // Compared as doubles first, so a huge number cannot wrap
    if start as f64 + offset + length > bytes.len() as f64 {
        return None;
    }
    let from = start.saturating_add(offset as usize);
    bytes.get(from..from.saturating_add(length as usize))
}

/// Where the binary tail's data starts: past a marker of unknown length that begins at the first NUL. The first length
/// for which every entry lies inside the file and starts like its MIME type says wins.
fn find_tail(bytes: &[u8], nul: usize, entries: &[(String, (f64, f64))]) -> Option<usize> {
    // Without blob entries there is no tail to find
    if entries.is_empty() {
        return None;
    }
    // The NUL is the first marker byte
    (1..=MAX_MARKER).map(|length| nul.saturating_add(length)).find(|&start| {
        entries.iter().all(|(mime, at)| {
            blob_at(bytes, start, *at).is_some_and(|b| looks_like_data(b.get(..b.len().min(16)).unwrap_or(b), mime))
        })
    })
}

/// Whether a name is an array index, which JavaScript lists first and in number order.
fn index_key(name: &str) -> Option<u32> {
    let n: u32 = name.parse().ok()?;
    (n < u32::MAX && n.to_string() == name).then_some(n)
}

/// The images of the file's `images` map: inline base64 or entries of the tail. Undecodable ones are present without
/// bytes.
fn read_images(root: &Json, bytes: &[u8], nul: Option<usize>, limits: &OpenLimits) -> HashMap<String, VImage> {
    let mut out = HashMap::new();
    let Some(Json::Obj(members)) = root.get("images") else { return out };
    // Object.keys order: array indexes first, ascending, then the rest as written
    let mut ordered: Vec<&(Box<str>, Json)> = members.iter().collect();
    ordered.sort_by_key(|m| index_key(&m.0).map_or((1, 0), |n| (0, n)));
    ordered.truncate(MAX_IMAGES);
    let mime_of = |e: &Json| e.get("mime").and_then(Json::as_str).unwrap_or_default().to_owned();
    // 1. Collect the blob entries so the tail can be located once for all of them
    let entries: Vec<(String, (f64, f64))> =
        ordered.iter().filter_map(|(_, e)| blob_ref(e.get("blob")).map(|at| (mime_of(e), at))).collect();
    let tail = nul.and_then(|nul| find_tail(bytes, nul, &entries));
    // 2. Each image is capped by the part limit, all together by the total limit
    let mut total = 0u64;
    for (name, entry) in ordered {
        if !entry.is_object() {
            continue;
        }
        // Once the total is passed every later image is refused, so none is copied; a blob is measured before it is
        let spent = total > limits.max_total_bytes;
        let data: Option<Vec<u8>> = match (blob_ref(entry.get("blob")), tail) {
            _ if spent => None,
            (Some(at), Some(tail)) => {
                blob_at(bytes, tail, at).filter(|b| b.len() as u64 <= limits.max_part_bytes).map(<[u8]>::to_vec)
            }
            _ => {
                let text = entry.get("data").and_then(Json::as_str);
                text.and_then(|t| base64_decode(t, limits.max_part_bytes))
            }
        };
        let data = data.filter(|d| {
            let size = d.len() as u64;
            // An image refused for the part limit does not count towards the total
            if size > limits.max_part_bytes {
                return false;
            }
            total = total.saturating_add(size);
            total <= limits.max_total_bytes
        });
        out.insert(name.to_string(), VImage { mime: mime_of(entry), bytes: data.map(Arc::from) });
    }
    out
}

/// Reads a `VectorCraft` file into the document model.
///
/// # Errors
/// A damaged file, a version newer than [`MAX_VERSION`], or a limit.
pub fn read_vector_file(input: &[u8], limits: &OpenLimits) -> Result<VDocument, EngineError> {
    // 1. Compressed files are unpacked first, within a cap tied to the open limits
    let unpacked;
    let bytes = if is_gzip(input) {
        unpacked = gunzip_bounded(input, MAX_UNPACKED.min(limits.max_total_bytes))?;
        unpacked.as_slice()
    } else {
        input
    };
    // 2. The JSON ends at the first NUL (the binary tail's marker begins with one)
    let nul = bytes.iter().position(|&b| b == 0);
    let json_bytes = nul.and_then(|n| bytes.get(..n)).unwrap_or(bytes);
    // 3. A leading byte-order mark is dropped; bad UTF-8 is replaced, as TextDecoder does
    let text = String::from_utf8_lossy(json_bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(json_bytes));
    let root = json::parse(&text).map_err(|_| corrupt("not a VectorCraft file"))?;
    drop(text);
    // 4. The header: the format name (the old one still opens) and a version this reader knows
    let format = root.get("format").and_then(Json::as_str).unwrap_or_default();
    if format != "vectorcraft" && format != "drawcraft" {
        return Err(corrupt("not a VectorCraft file"));
    }
    let version = crate::model::num(root.get("version"), 0.0);
    if version > MAX_VERSION {
        let format = format!("vectorcraft v{}", vd_engine_base::js::number_to_string(version));
        return Err(EngineError::UnsupportedFormat { format, legacy: false });
    }
    // 5. Images, then the document
    let images = read_images(&root, bytes, nul, limits);
    crate::model::read_document(&root, images)
}
