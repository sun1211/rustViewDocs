//! Stream filters (ISO 32000-2 §7.4): Flate, LZW, ASCII85, ASCIIHex, RunLength and the PNG/TIFF predictors. Image
//! codecs (DCT, CCITT, JBIG2, JPX) stop the chain and are returned to the caller, which knows the image's size.
//! Decoding is tolerant (a damaged stream keeps what was decoded) and bounded (the output cap is checked as bytes appear).
// Ported: $SRC packages/engine-ts/src/pdf/filters.ts
// Engine: $PDFCRAFT filters::decode_tolerant / decode, hayro-syntax filter/{lzw_flate,ascii_85,ascii_hex,run_length}

use std::sync::Arc;

use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::{DecompressorOxide, TINFL_LZ_DICT_SIZE, decompress, inflate_flags};
use vd_contracts::EngineError;

use crate::objects::{PdfDict, PdfObj, PdfStream, entry};
use crate::parser::hex_val;

/// Resolves a reference to its object.
pub type Resolve<'a> = dyn Fn(&PdfObj) -> Result<PdfObj, EngineError> + 'a;

/// Filters that produce pixels and need the image dictionary; the chain ends at one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFilter {
    Dct,
    Jpx,
    Jbig2,
    CcittFax,
}

/// An image codec left for the image decoder, with its decode parameters.
#[derive(Clone, Debug)]
pub struct ImageCodec {
    pub filter: ImageFilter,
    pub parms: Option<Arc<PdfDict>>,
}

/// Bytes a filter produced; `partial` when it hit damaged data and returned what it had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoded {
    pub data: Vec<u8>,
    pub partial: bool,
}

/// The result of running a stream's filter chain.
#[derive(Clone, Debug)]
pub struct DecodedStream {
    /// Bytes after every non-image filter.
    pub data: Vec<u8>,
    /// Set when the chain ends in an image codec.
    pub image: Option<ImageCodec>,
    pub partial: bool,
}

/// One entry of a filter chain, under its full name.
pub(crate) struct Filter {
    pub name: String,
    pub parms: Option<Arc<PdfDict>>,
}

/// Most filters of one chain that are applied.
const MAX_FILTERS: usize = 16;

/// Full filter name for an inline-image abbreviation (ISO 32000-2 Table 93); other names pass through.
#[must_use]
pub fn filter_name(name: &str) -> &str {
    // Inline images abbreviate filter names
    match name {
        "Fl" => "FlateDecode",
        "LZW" => "LZWDecode",
        "A85" => "ASCII85Decode",
        "AHx" => "ASCIIHexDecode",
        "RL" => "RunLengthDecode",
        "CCF" => "CCITTFaxDecode",
        "DCT" => "DCTDecode",
        // Full names are used everywhere else
        _ => name,
    }
}

/// The filters of a stream dictionary with their parameter dictionaries, in application order.
pub(crate) fn filter_chain(dict: &PdfDict, resolve: &Resolve) -> Result<Vec<Filter>, EngineError> {
    // /Filter is a name or an array of names, /DecodeParms aligned with it (inline images use /F and /DP)
    let pick = |long: &str, short: &str| {
        let first = entry(dict, long);
        resolve(if first.is_null() { entry(dict, short) } else { first })
    };
    let f = pick("Filter", "F")?;
    let p = pick("DecodeParms", "DP")?;
    let listed = |o: &PdfObj| -> Result<Vec<PdfObj>, EngineError> {
        match o {
            PdfObj::Array(a) => a.iter().map(resolve).collect(),
            PdfObj::Null => Ok(Vec::new()),
            other => Ok(vec![other.clone()]),
        }
    };
    let (names, parms) = (listed(&f)?, listed(&p)?);
    // A single parameter dictionary belongs to a single filter; arrays are matched by position
    let parms_at = |i: usize| if f.as_array().is_some() || i == 0 { parms.get(i) } else { None };
    // Entries that are not names are skipped but keep their position
    Ok(names
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let name = filter_name(n.as_name()?).to_owned();
            Some(Filter { name, parms: parms_at(i).and_then(|o| o.as_dict()).cloned() })
        })
        .take(MAX_FILTERS)
        .collect())
}

/// Runs the whole chain of a stream. `max_output` bounds every filter's output (a decompression bomb is a limit error).
pub fn decode_stream(stream: &PdfStream, resolve: &Resolve, max_output: usize) -> Result<DecodedStream, EngineError> {
    let chain = filter_chain(&stream.dict, resolve)?;
    let mut data: Option<Vec<u8>> = None;
    let mut partial = false;
    let mut image = None;
    // Apply each filter in order; an image codec ends the chain and is handed back
    for Filter { name, parms } in chain {
        let codec = match name.as_str() {
            "DCTDecode" => Some(ImageFilter::Dct),
            "JPXDecode" => Some(ImageFilter::Jpx),
            "JBIG2Decode" => Some(ImageFilter::Jbig2),
            "CCITTFaxDecode" => Some(ImageFilter::CcittFax),
            _ => None,
        };
        if let Some(filter) = codec {
            image = Some(ImageCodec { filter, parms });
            break;
        }
        let input: &[u8] = data.as_deref().unwrap_or(&stream.raw);
        // Unknown filters (and /Crypt, handled when the object was read) leave the data as they found it
        if let Some(out) = apply_filter(&name, input, parms.as_deref(), resolve, max_output)? {
            partial |= out.partial;
            data = Some(out.data);
        }
    }
    // With no filter applied the raw bytes are the result
    Ok(DecodedStream { data: data.unwrap_or_else(|| stream.raw.to_vec()), image, partial })
}

/// One non-image filter; `None` for a filter that changes nothing.
fn apply_filter(
    name: &str,
    data: &[u8],
    parms: Option<&PdfDict>,
    resolve: &Resolve,
    max: usize,
) -> Result<Option<Decoded>, EngineError> {
    // Only Flate and LZW take a predictor
    Ok(Some(match name {
        "FlateDecode" => {
            let r = inflate(data, max)?;
            Decoded { data: predict(r.data, parms, resolve, max)?, partial: r.partial }
        }
        "LZWDecode" => {
            // EarlyChange defaults to 1 (the code width grows one code early)
            let early = number(parms, "EarlyChange", resolve)?.unwrap_or(1.0);
            let r = lzw_decode(data, early != 0.0, max)?;
            Decoded { data: predict(r.data, parms, resolve, max)?, partial: r.partial }
        }
        "ASCII85Decode" => ascii85(data, max)?,
        "ASCIIHexDecode" => ascii_hex(data, max)?,
        "RunLengthDecode" => run_length(data, max)?,
        _ => return Ok(None),
    }))
}

/// A resolved number of the decode parameters.
fn number(parms: Option<&PdfDict>, key: &str, resolve: &Resolve) -> Result<Option<f64>, EngineError> {
    // No parameter dictionary means every default
    match parms {
        Some(p) => Ok(resolve(entry(p, key))?.number()),
        None => Ok(None),
    }
}

/// The output cap was passed.
fn too_long(value: usize, max: usize) -> EngineError {
    EngineError::Limit { limit: "maxStreamBytes".into(), value: Some(value as u64), max: Some(max as u64) }
}

/// Appends to a decoder's output, refusing to pass the cap before anything grows.
fn append(out: &mut Vec<u8>, bytes: &[u8], max: usize) -> Result<(), EngineError> {
    let need = out.len().saturating_add(bytes.len());
    // The cap is checked before the buffer grows
    if need > max {
        return Err(too_long(need, max));
    }
    out.extend_from_slice(bytes);
    Ok(())
}

/// Bytes fed to the inflater at a time. A slice that hits damage is dropped whole, as fflate (which $SRC uses) drops it.
const INFLATE_SLICE: usize = 4096;

/// One raw-deflate run: the bytes it gave, and whether it reached the end of the stream.
fn run_inflate(data: &[u8], max: usize) -> Result<(Vec<u8>, bool), EngineError> {
    let mut state = DecompressorOxide::new();
    // A 32 KiB window that the output goes round in, so memory follows what is kept, not what is claimed
    let mut window = vec![0; TINFL_LZ_DICT_SIZE];
    let mut at = 0;
    let mut out = Vec::new();
    for mut slice in data.chunks(INFLATE_SLICE) {
        let kept = out.len();
        // Drain the slice: each round fills at most the rest of the window
        loop {
            let flags = inflate_flags::TINFL_FLAG_HAS_MORE_INPUT;
            let (status, used, written) = decompress(&mut state, slice, &mut window, at, flags);
            append(&mut out, window.get(at..at.saturating_add(written)).unwrap_or_default(), max)?;
            at = at.saturating_add(written) % TINFL_LZ_DICT_SIZE;
            slice = slice.get(used..).unwrap_or_default();
            match status {
                TINFLStatus::HasMoreOutput => {}
                TINFLStatus::NeedsMoreInput => break,
                // Bytes after the end of the stream are ignored
                TINFLStatus::Done => return Ok((out, true)),
                _ => {
                    out.truncate(kept);
                    return Ok((out, false));
                }
            }
        }
    }
    // Empty input is not a cut stream
    Ok((out, data.is_empty()))
}

/// zlib/deflate decoding that keeps the bytes decoded before an error.
pub fn inflate(data: &[u8], max: usize) -> Result<Decoded, EngineError> {
    // 1. Skip a valid two-byte zlib header (six bytes with a preset dictionary); otherwise the bytes are raw deflate
    let start = match data {
        [method, flags, ..] if method & 0x0f == 8 && u16::from_be_bytes([*method, *flags]).is_multiple_of(31) => {
            if flags & 0x20 != 0 {
                6
            } else {
                2
            }
        }
        _ => 0,
    };
    // 2. Run it; a stream that ends early or breaks keeps what it gave
    let (mut out, mut done) = run_inflate(data.get(start..).unwrap_or_default(), max)?;
    // Nothing decoded and a header was skipped: the header was a coincidence, try raw deflate from the first byte
    if !done && out.is_empty() && start > 0 {
        (out, done) = run_inflate(data, max)?;
    }
    Ok(Decoded { data: out, partial: !done })
}

/// LZW codes are 9 to 12 bits.
const LZW_CODES: usize = 4096;

/// The LZW string table: each entry is its prefix entry plus one byte.
struct LzwTable {
    prefix: Vec<u16>,
    suffix: Vec<u8>,
    length: Vec<u16>,
}

impl LzwTable {
    fn new() -> Self {
        // Entries 0..255 are the single bytes
        let mut table = Self { prefix: vec![0; LZW_CODES], suffix: vec![0; LZW_CODES], length: vec![0; LZW_CODES] };
        for (i, (suffix, length)) in table.suffix.iter_mut().zip(&mut table.length).take(256).enumerate() {
            *suffix = i.to_le_bytes()[0];
            *length = 1;
        }
        table
    }

    fn set(&mut self, code: usize, prefix: usize, suffix: u8) {
        // A string is one byte longer than its prefix
        let length = self.length.get(prefix).copied().unwrap_or(0).wrapping_add(1);
        // All three arrays have one slot per code
        if let (Some(p), Some(s), Some(l)) =
            (self.prefix.get_mut(code), self.suffix.get_mut(code), self.length.get_mut(code))
        {
            *p = u16::try_from(prefix).unwrap_or(0);
            *s = suffix;
            *l = length;
        }
    }

    /// Appends the string of `code` and returns its first byte.
    fn emit(&self, code: usize, out: &mut Vec<u8>, max: usize) -> Result<u8, EngineError> {
        let mut tmp = vec![0_u8; usize::from(self.length.get(code).copied().unwrap_or(0))];
        // Walk the prefix chain backwards, filling the string from its end
        let mut c = code;
        for slot in tmp.iter_mut().rev() {
            *slot = self.suffix.get(c).copied().unwrap_or(0);
            c = usize::from(self.prefix.get(c).copied().unwrap_or(0));
        }
        // The finished string counts against the cap like any output
        append(out, &tmp, max)?;
        Ok(tmp.first().copied().unwrap_or(0))
    }
}

/// LZW decoding (§7.4.4): 9–12 bit codes, clear = 256, end = 257, optional early change.
pub fn lzw_decode(data: &[u8], early: bool, max: usize) -> Result<Decoded, EngineError> {
    // Codes start at 9 bits with 258 as the first free entry
    let mut table = LzwTable::new();
    let mut out = Vec::new();
    let (mut next_code, mut code_len) = (258_usize, 9_u32);
    let mut prev: Option<usize> = None;
    let (mut bits, mut count) = (0_u32, 0_u32);
    let mut input = data.iter();
    let mut partial = false;
    // Read codes until the end code or the end of the data
    loop {
        while count < code_len {
            let Some(&b) = input.next() else { break };
            bits = (bits << 8) | u32::from(b);
            count = count.saturating_add(8);
        }
        if count < code_len {
            break;
        }
        // The top `code_len` bits are the code; the rest stay buffered (never more than 19 bits)
        count = count.saturating_sub(code_len);
        let code = (bits >> count) as usize & (1_usize << code_len).wrapping_sub(1);
        bits &= (1_u32 << count).wrapping_sub(1);
        if code == 256 {
            (next_code, code_len, prev) = (258, 9, None);
            continue;
        }
        if code == 257 {
            break;
        }
        let Some(before) = prev else {
            // The first code after a clear must be a literal
            if code > 255 {
                partial = true;
                break;
            }
            append(&mut out, &[code.to_le_bytes()[0]], max)?;
            prev = Some(code);
            continue;
        };
        let first = if code < next_code {
            table.emit(code, &mut out, max)?
        } else if code == next_code && next_code < LZW_CODES {
            // The "KwKwK" case: the string is the previous string plus its own first byte
            let first = table.emit(before, &mut out, max)?;
            append(&mut out, &[first], max)?;
            first
        } else {
            partial = true;
            break;
        };
        // Add prev + first(cur) to the table while there is room
        if next_code < LZW_CODES {
            table.set(next_code, before, first);
            next_code = next_code.saturating_add(1);
        }
        // The code width grows when the table reaches the next power of two (one code early by default)
        let limit = next_code.saturating_add(usize::from(early));
        if limit >= 2048 {
            code_len = 12;
        } else if limit >= 1024 {
            code_len = 11;
        } else if limit >= 512 {
            code_len = 10;
        }
        prev = Some(code);
    }
    Ok(Decoded { data: out, partial })
}

/// ASCII85 decoding (§7.4.3): five characters make four bytes; `z` is four zero bytes; `~>` ends the data.
fn ascii85(data: &[u8], max: usize) -> Result<Decoded, EngineError> {
    // Output grows only through `append`, which holds the cap
    let mut out = Vec::new();
    let mut group = Vec::with_capacity(5);
    // A group of n characters (2..5) yields n-1 bytes after padding with 'u' (84)
    let flush = |group: &[u8], out: &mut Vec<u8>| {
        let digits = group.iter().copied().chain(std::iter::repeat(84)).take(5);
        let v = digits.fold(0_u64, |v, d| v.wrapping_mul(85).wrapping_add(u64::from(d)));
        let bytes = [(v >> 24), (v >> 16), (v >> 8), v].map(|b| b.to_le_bytes()[0]);
        append(out, bytes.get(..group.len().saturating_sub(1)).unwrap_or_default(), max)
    };
    // The optional "<~" prefix is skipped; characters '!'..'u' accumulate; everything else is ignored
    for &c in data.strip_prefix(b"<~").unwrap_or(data) {
        if c == b'~' {
            break;
        }
        if c == b'z' && group.is_empty() {
            append(&mut out, &[0; 4], max)?;
            continue;
        }
        if !(b'!'..=b'u').contains(&c) {
            continue;
        }
        group.push(c.wrapping_sub(b'!'));
        if group.len() == 5 {
            flush(&group, &mut out)?;
            group.clear();
        }
    }
    // A final partial group of 2–4 characters still yields bytes
    if group.len() >= 2 {
        flush(&group, &mut out)?;
    }
    Ok(Decoded { data: out, partial: false })
}

/// ASCIIHex decoding (§7.4.2): pairs of hex digits; `>` ends the data; an odd last digit is padded with 0.
fn ascii_hex(data: &[u8], max: usize) -> Result<Decoded, EngineError> {
    let mut out = Vec::new();
    let mut hi: Option<u8> = None;
    // Pair up digits, skipping everything that is not hex
    for &c in data.iter().take_while(|&&c| c != b'>') {
        let Some(v) = hex_val(c) else { continue };
        match hi.take() {
            None => hi = Some(v),
            Some(h) => append(&mut out, &[h.wrapping_mul(16).wrapping_add(v)], max)?,
        }
    }
    // An odd last digit is the high half of a byte
    if let Some(h) = hi {
        append(&mut out, &[h.wrapping_mul(16)], max)?;
    }
    Ok(Decoded { data: out, partial: false })
}

/// RunLength decoding (§7.4.5): 0..127 copies the next n+1 bytes, 129..255 repeats the next byte 257-n times, 128 ends.
fn run_length(data: &[u8], max: usize) -> Result<Decoded, EngineError> {
    let mut out = Vec::new();
    let mut rest = data;
    // Each run is a length byte followed by literal bytes or one repeated byte
    while let Some((&n, after)) = rest.split_first() {
        if n == 128 {
            break;
        }
        rest = after;
        if n < 128 {
            // A literal run cut short by the end of the data copies what is there
            let take = rest.len().min(usize::from(n).saturating_add(1));
            let (literal, left) = rest.split_at_checked(take).unwrap_or((rest, &[]));
            append(&mut out, literal, max)?;
            rest = left;
        } else {
            let Some((&b, left)) = rest.split_first() else { break };
            // n is above 128 here, so the repeat is 2 to 128 bytes
            let times = 257_usize.saturating_sub(usize::from(n));
            append(&mut out, [b; 128].get(..times).unwrap_or_default(), max)?;
            rest = left;
        }
    }
    Ok(Decoded { data: out, partial: false })
}

/// Undoes a PNG (10–15) or TIFF (2) predictor from /DecodeParms. Parameters outside sane ranges change nothing.
fn predict(data: Vec<u8>, parms: Option<&PdfDict>, resolve: &Resolve, max: usize) -> Result<Vec<u8>, EngineError> {
    let predictor = number(parms, "Predictor", resolve)?.unwrap_or(1.0);
    if predictor < 2.0 {
        return Ok(data);
    }
    let colors = number(parms, "Colors", resolve)?.unwrap_or(1.0);
    let bpc = number(parms, "BitsPerComponent", resolve)?.unwrap_or(8.0);
    let columns = number(parms, "Columns", resolve)?.unwrap_or(1.0);
    // Guard the three numbers: they come from the file and size the row buffers
    let whole = |v: f64, max: u32| v.fract() == 0.0 && v >= 1.0 && v <= f64::from(max);
    if !whole(colors, 32) || ![1.0, 2.0, 4.0, 8.0, 16.0].contains(&bpc) || !whole(columns, 1 << 24) {
        return Ok(data);
    }
    let (colors, bpc, columns) = (colors as usize, bpc as usize, columns as usize);
    // At most 32 × 16 × 2^24 bits: no overflow in 64 bits
    let bits = colors.saturating_mul(bpc);
    let row = bits.saturating_mul(columns).div_ceil(8);
    let step = bits.div_ceil(8).max(1);
    // Predictor 2 is TIFF; 10 to 15 are PNG row filters
    if predictor == 2.0 {
        return Ok(tiff_predict(data, row, colors, bpc));
    }
    // PNG predictors: every row starts with its own filter type byte
    let stride = row.saturating_add(1);
    let size = data.len().div_ceil(stride).saturating_mul(row);
    if size > max {
        return Err(too_long(size, max));
    }
    Ok(png_predict(&data, row, step, size))
}

/// Undoes the PNG row filters into `size` bytes.
fn png_predict(data: &[u8], row: usize, step: usize, size: usize) -> Vec<u8> {
    // The caller checked `size` against the cap
    let mut out = vec![0_u8; size];
    for (r, filtered) in data.chunks(row.saturating_add(1)).enumerate() {
        let (done, rest) = out.split_at_mut(r.saturating_mul(row));
        let prev = done.get(done.len().saturating_sub(row)..).filter(|p| p.len() == row);
        let Some(cur) = rest.get_mut(..row) else { break };
        let kind = filtered.first().copied().unwrap_or(0);
        // The last row of a truncated stream may be short: missing bytes read as 0
        for i in 0..row {
            let x = filtered.get(i.saturating_add(1)).copied().unwrap_or(0);
            // Neighbours outside the picture read as 0
            let left = i.checked_sub(step);
            let a = left.and_then(|l| cur.get(l)).copied().unwrap_or(0);
            let b = prev.and_then(|p| p.get(i)).copied().unwrap_or(0);
            let c = left.and_then(|l| prev?.get(l)).copied().unwrap_or(0);
            // Sub, Up, Average, Paeth; any other type stores the byte as it is
            let add = match kind {
                1 => a,
                2 => b,
                3 => (u16::from(a).wrapping_add(u16::from(b)) >> 1).to_le_bytes()[0],
                4 => paeth(a, b, c),
                _ => 0,
            };
            if let Some(slot) = cur.get_mut(i) {
                *slot = x.wrapping_add(add);
            }
        }
    }
    out
}

/// Paeth: the neighbour closest to a + b - c.
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    // The estimate from the left, upper and upper-left neighbours
    let p = i16::from(a).wrapping_add(b.into()).wrapping_sub(c.into());
    let distance = |v: u8| p.wrapping_sub(v.into()).unsigned_abs();
    let (pa, pb, pc) = (distance(a), distance(b), distance(c));
    // Ties go to the left, then the upper neighbour
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// TIFF predictor 2: each sample is the difference to the one `colors` samples to its left. Only 8 and 16 bit samples
/// are handled; packed samples are left as they are.
fn tiff_predict(mut data: Vec<u8>, row: usize, colors: usize, bpc: usize) -> Vec<u8> {
    // Every whole row restarts from its own first samples
    for line in data.chunks_exact_mut(row.max(1)) {
        if bpc == 8 {
            for i in colors..line.len() {
                let left = line.get(i.wrapping_sub(colors)).copied().unwrap_or(0);
                if let Some(v) = line.get_mut(i) {
                    *v = v.wrapping_add(left);
                }
            }
        } else if bpc == 16 {
            // Big-endian pairs, `colors` samples apart
            let back = colors.saturating_mul(2);
            for o in (back..line.len().saturating_sub(1)).step_by(2) {
                let pair = |line: &[u8], at: usize| match line.get(at..at.saturating_add(2)) {
                    Some(&[hi, lo]) => u16::from_be_bytes([hi, lo]),
                    _ => 0,
                };
                // Sixteen-bit samples add modulo 2^16
                let sum = pair(line, o).wrapping_add(pair(line, o.wrapping_sub(back)));
                if let Some(slot) = line.get_mut(o..o.saturating_add(2)) {
                    slot.copy_from_slice(&sum.to_be_bytes());
                }
            }
        }
    }
    data
}
