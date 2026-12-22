//! OPC package (ZIP + relationships) with safety limits (`$SRC` `package/opc.ts`, which inflates with `fflate`).
//! Read-only.

use std::collections::HashMap;
use std::sync::Arc;

use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::{DecompressorOxide, TINFL_LZ_DICT_SIZE, decompress, inflate_flags};
use vd_contracts::{EngineError, OpenLimits};
use vd_doc_rules::lru::LruCache;

use super::xml::{OnClose, XNode, XmlLimits, kids, parse_xml, parse_xml_streamed};
use super::{corrupt, limit, u16_at, u32_at};
use crate::js;

/// Byte budget for the inflated media parts of one package; a part above it is never kept.
const MEDIA_BUDGET_BYTES: u64 = 64 * 1024 * 1024;

/// Parts above this size are checked for their compression ratio; small XML legitimately compresses very well.
const RATIO_CHECK_ABOVE: u64 = 1024 * 1024;

/// A 32-bit field that says "see the ZIP64 extra field".
const IN_ZIP64: u64 = 0xffff_ffff;

struct Entry {
    name: String,
    /// ZIP compression method: 0 stored, 8 deflate.
    method: u32,
    flags: u32,
    csize: u64,
    usize: u64,
    /// Where the local header starts.
    offset: u64,
}

/// A link from a part to another part or to the outside world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relationship {
    pub id: String,
    /// The last segment of the type URI.
    pub kind: String,
    pub target: String,
    /// External targets are kept verbatim and never fetched.
    pub external: bool,
}

/// A target relative to the part that names it, as a part name. `..` cannot leave the package.
#[must_use]
pub fn resolve_part_name(base: &str, target: &str) -> String {
    // Absolute targets start at the package root; relative ones at the source part's folder
    let folder = base.rfind('/').and_then(|i| base.get(..=i)).unwrap_or("");
    let full = target.strip_prefix('/').map_or_else(|| format!("{folder}{target}"), str::to_owned);
    let mut out: Vec<&str> = Vec::new();
    for segment in full.split('/') {
        match segment {
            "" | "." => {}
            // Popping an empty list stays at the root
            ".." => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out.join("/")
}

/// The MIME type of a picture part, by its extension.
#[must_use]
pub fn mime_for_part(name: &str) -> Option<&'static str> {
    // Only picture types are named
    // A name without a dot counts as its own extension, as in `$SRC`
    let extension = name.rsplit('.').next().unwrap_or(name).to_lowercase();
    Some(match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        _ => return None,
    })
}

/// Pictures and other media: the only parts whose inflated bytes are kept between reads.
fn is_media_part(name: &str) -> bool {
    // By extension, or by the folder Office and design files use; the last segment is the file, not a folder
    let in_media_folder = || {
        let folders = name.rsplit_once('/').map_or("", |(folders, _)| folders);
        folders.split('/').any(|f| f.eq_ignore_ascii_case("media") || f.eq_ignore_ascii_case("images"))
    };
    mime_for_part(name).is_some() || in_media_folder()
}

/// UTF-16 parts (byte-order mark FF FE or FE FF) are rare but legal.
fn is_utf16(bytes: &[u8]) -> bool {
    matches!(bytes, [0xff, 0xfe, ..] | [0xfe, 0xff, ..])
}

/// `TextDecoder`: the mark picks the encoding and is dropped; bad input becomes U+FFFD.
fn decode_text(bytes: &[u8]) -> String {
    // Two bytes make a code unit, in the order the mark says
    if is_utf16(bytes) {
        let little = bytes.first() == Some(&0xff);
        let body = bytes.get(2..).unwrap_or_default();
        let units = body
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| if little { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) });
        let mut text: String = char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).collect();
        // A trailing odd byte is half a unit
        if !body.len().is_multiple_of(2) {
            text.push('\u{fffd}');
        }
        return text;
    }
    decode_utf8(bytes)
}

/// UTF-8 with a leading mark dropped; names are always read this way.
fn decode_utf8(bytes: &[u8]) -> String {
    // Bad sequences become U+FFFD
    String::from_utf8_lossy(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes)).into_owned()
}

/// Raw deflate into exactly `size` bytes. A stream that holds more is cut there, and a shorter one gives what it has,
/// as `fflate` does; a damaged or truncated one is an error.
fn inflate(data: &[u8], size: usize) -> Option<Vec<u8>> {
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

/// An open package. Nothing is inflated until a part is asked for.
pub struct OpcPackage {
    zip: Vec<u8>,
    limits: OpenLimits,
    /// In directory order.
    entries: Vec<Entry>,
    /// Lower-case name to index: part names are case-insensitive in practice.
    lower: HashMap<String, usize>,
    xml_cache: HashMap<usize, Arc<XNode>>,
    /// A picture shown by many slides is read from the ZIP once, so it is always the same allocation.
    media: LruCache<Arc<[u8]>>,
}

impl OpcPackage {
    /// Reads the central directory.
    ///
    /// # Errors
    /// `CorruptDocument` for a bad directory or duplicate names, `NeedsPassword` for ZIP encryption, `Limit` past the
    /// entry, part, total or ratio limit.
    pub fn open(zip: Vec<u8>, limits: OpenLimits) -> Result<Self, EngineError> {
        // Every limit is checked here, before anything is inflated
        // The media budget never exceeds what the package may hold in total
        let budget = MEDIA_BUDGET_BYTES.min(limits.max_total_bytes);
        let size_of: fn(&Arc<[u8]>) -> u64 = |bytes| bytes.len() as u64;
        let media = LruCache::new(budget, size_of);
        let mut package =
            Self { zip, limits, entries: Vec::new(), lower: HashMap::new(), xml_cache: HashMap::new(), media };
        package.read_directory()?;
        Ok(package)
    }

    fn read_directory(&mut self) -> Result<(), EngineError> {
        // Order of the checks as in `$SRC`: it decides which error a bad file gives
        let zip = &self.zip;
        // The end-of-directory record sits within the last 22 bytes plus a comment of at most 65,535
        let found = zip
            .len()
            .checked_sub(22)
            .and_then(|last| (last.saturating_sub(65_535)..=last).rev().find(|&i| u32_at(zip, i) == 0x0605_4b50));
        let end = found.ok_or_else(|| corrupt("no ZIP directory"))?;
        let count = u16_at(zip, end.saturating_add(10));
        // Zip-bomb defence: the number of entries
        if count > self.limits.max_zip_entries {
            let max = u64::from(self.limits.max_zip_entries);
            return Err(limit("maxZipEntries", Some(u64::from(count)), Some(max)));
        }
        let zip64 = has_zip64(zip, end);
        let mut at = u32_at(zip, end.saturating_add(16)) as usize;
        let mut total = 0u64;
        // One 46-byte header per entry, then its name, extra field and comment
        for _ in 0..count {
            if at.saturating_add(46) > zip.len() || u32_at(zip, at) != 0x0201_4b50 {
                return Err(corrupt("bad ZIP directory"));
            }
            let flags = u16_at(zip, at.saturating_add(8));
            let size = u64::from(u32_at(zip, at.saturating_add(24)));
            let name_len = u16_at(zip, at.saturating_add(28)) as usize;
            let extra_len = u16_at(zip, at.saturating_add(30)) as usize;
            let comment_len = u16_at(zip, at.saturating_add(32)) as usize;
            let name_at = at.saturating_add(46);
            let extra_at = name_at.saturating_add(name_len);
            let name = decode_name(zip, name_at, name_len);
            let mut entry = Entry {
                name,
                method: u16_at(zip, at.saturating_add(10)),
                flags,
                csize: u64::from(u32_at(zip, at.saturating_add(20))),
                usize: size,
                offset: u64::from(u32_at(zip, at.saturating_add(42))),
            };
            if zip64 {
                read_zip64(zip, extra_at, extra_len, &mut entry);
            }
            at = extra_at.saturating_add(extra_len).saturating_add(comment_len);
            // Directory entries hold no data
            if entry.name.ends_with('/') {
                continue;
            }
            // Bit 0 = ZIP-level encryption: say so instead of failing with garbage
            if flags & 1 != 0 {
                return Err(EngineError::NeedsPassword);
            }
            // Two names that differ at most by case are ambiguous, a classic smuggling trick
            let key = entry.name.to_lowercase();
            if self.lower.contains_key(&key) {
                return Err(corrupt("duplicate ZIP entry"));
            }
            // The declared size of one part, then of all of them together
            let max_part = self.limits.max_part_bytes;
            if size > max_part {
                return Err(limit("maxPartBytes", Some(size), Some(max_part)));
            }
            total = total.saturating_add(size);
            if total > self.limits.max_total_bytes {
                return Err(limit("maxTotalBytes", Some(total), Some(self.limits.max_total_bytes)));
            }
            let ratio = size as f64 / entry.csize.max(1) as f64;
            if size > RATIO_CHECK_ABOVE && ratio > self.limits.max_compression_ratio {
                return Err(limit("maxCompressionRatio", None, None));
            }
            self.lower.insert(key, self.entries.len());
            self.entries.push(entry);
        }
        Ok(())
    }

    /// Part names, in directory order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        // Directory entries were left out
        self.entries.iter().map(|e| e.name.as_str())
    }

    /// Whether a part of this name exists, whatever its case.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.lower.contains_key(&name.to_lowercase())
    }

    /// The limits the package was opened with.
    #[must_use]
    pub fn limits(&self) -> &OpenLimits {
        &self.limits
    }

    fn find(&self, name: &str) -> Option<usize> {
        // Resolves to the stored spelling
        self.lower.get(&name.to_lowercase()).copied()
    }

    /// The inflated bytes of a part; `None` when there is no such part. Media parts are kept, so the same picture is
    /// the same allocation.
    ///
    /// # Errors
    /// `CorruptDocument` when the data cannot be read, `Limit` when it is larger than a part may be.
    pub fn bytes(&mut self, name: &str) -> Result<Option<Arc<[u8]>>, EngineError> {
        let Some(index) = self.find(name) else { return Ok(None) };
        let Some(entry) = self.entries.get(index) else { return Ok(None) };
        // A media part read before is answered from memory
        let media = is_media_part(&entry.name);
        if media && let Some(kept) = self.media.get(&entry.name) {
            return Ok(Some(Arc::clone(kept)));
        }
        // `fflate` reads a name without the UTF-8 flag as Latin-1, so `$SRC` never finds such a non-ASCII part
        if entry.flags & 0x800 == 0 && !entry.name.is_ascii() {
            return Ok(None);
        }
        let out: Arc<[u8]> = self.read(entry)?.into();
        // The declared size in the header can lie
        let (len, max) = (out.len() as u64, self.limits.max_part_bytes);
        if len > max {
            return Err(limit("maxPartBytes", Some(len), Some(max)));
        }
        if media {
            self.media.set(&entry.name, Arc::clone(&out));
        }
        Ok(Some(out))
    }

    fn read(&self, entry: &Entry) -> Result<Vec<u8>, EngineError> {
        let unreadable = || corrupt(&format!("cannot read part {}", entry.name));
        // The data follows the local header, whose name and extra lengths are its own
        let header = usize::try_from(entry.offset).map_err(|_| unreadable())?;
        let name_len = u16_at(&self.zip, header.saturating_add(26)) as usize;
        let extra_len = u16_at(&self.zip, header.saturating_add(28)) as usize;
        let start = header.saturating_add(30).saturating_add(name_len).saturating_add(extra_len);
        // `$SRC` hands out zeros for data outside the file; that is damage, so it is reported
        if start > self.zip.len() {
            return Err(unreadable());
        }
        let csize = usize::try_from(entry.csize).unwrap_or(usize::MAX);
        let data = self.zip.get(start..start.saturating_add(csize).min(self.zip.len())).ok_or_else(unreadable)?;
        match entry.method {
            0 => Ok(data.to_vec()),
            // The size was checked against the part limit when the directory was read
            8 => usize::try_from(entry.usize).ok().and_then(|size| inflate(data, size)).ok_or_else(unreadable),
            _ => Err(unreadable()),
        }
    }

    /// The part as text.
    ///
    /// # Errors
    /// As [`Self::bytes`].
    pub fn text(&mut self, name: &str) -> Result<Option<String>, EngineError> {
        Ok(self.bytes(name)?.map(|bytes| decode_text(&bytes)))
    }

    /// The first `max_bytes` bytes of a part as text, for a look at the start of a large part.
    ///
    /// # Errors
    /// As [`Self::bytes`].
    pub fn text_head(&mut self, name: &str, max_bytes: usize) -> Result<Option<String>, EngineError> {
        let Some(bytes) = self.bytes(name)? else { return Ok(None) };
        // UTF-16 cannot be cut at any byte: decode all of it, then cut in code units
        if is_utf16(&bytes) {
            let max = i64::try_from(max_bytes).unwrap_or(i64::MAX);
            return Ok(Some(js::slice(&decode_text(&bytes), 0, Some(max))));
        }
        Ok(Some(decode_text(bytes.get(..max_bytes.min(bytes.len())).unwrap_or_default())))
    }

    fn xml_limits(&self) -> XmlLimits {
        // Depth and node count of every part are bounded
        XmlLimits { max_depth: self.limits.max_xml_depth, max_nodes: self.limits.max_xml_nodes }
    }

    /// The part parsed, and kept: relationships and styles are read many times.
    ///
    /// # Errors
    /// As [`Self::bytes`] and [`parse_xml`].
    pub fn xml(&mut self, name: &str) -> Result<Option<Arc<XNode>>, EngineError> {
        // Kept under the entry, so every spelling of a name shares one tree
        // A part that does not parse is not remembered
        let Some(index) = self.find(name) else { return Ok(None) };
        if let Some(kept) = self.xml_cache.get(&index) {
            return Ok(Some(Arc::clone(kept)));
        }
        let Some(text) = self.text(name)? else { return Ok(None) };
        let parsed = Arc::new(parse_xml(&text, self.xml_limits())?);
        self.xml_cache.insert(index, Arc::clone(&parsed));
        Ok(Some(parsed))
    }

    /// The part parsed with a hook, for parts too large to hold as a tree. Not kept: what the hook took is missing.
    ///
    /// # Errors
    /// As [`Self::xml`].
    pub fn xml_streamed(&mut self, name: &str, on_close: &mut OnClose<'_>) -> Result<Option<XNode>, EngineError> {
        let limits = self.xml_limits();
        self.text(name)?.map(|text| parse_xml_streamed(&text, limits, on_close)).transpose()
    }

    /// The relationships of a part (`""` for the package root), internal targets resolved to part names.
    ///
    /// # Errors
    /// As [`Self::xml`].
    pub fn rels(&mut self, part: &str) -> Result<Vec<Relationship>, EngineError> {
        // A part without relationships has none
        // The relationships of "a/b.xml" live in "a/_rels/b.xml.rels"
        let split = part.rfind('/').map_or(0, |i| i.saturating_add(1));
        let (folder, file) = part.split_at(split.min(part.len()));
        let Some(root) = self.xml(&format!("{folder}_rels/{file}.rels"))? else { return Ok(Vec::new()) };
        let read = |node: &&XNode| {
            let external = node.attr("TargetMode") == Some("External");
            let target = node.attr("Target").unwrap_or("");
            Relationship {
                id: node.attr("Id").unwrap_or("").to_owned(),
                kind: node.attr("Type").unwrap_or("").rsplit('/').next().unwrap_or("").to_owned(),
                target: if external { target.to_owned() } else { resolve_part_name(part, target) },
                external,
            }
        };
        Ok(kids(Some(&root), Some("Relationship")).iter().map(read).collect())
    }

    /// The relationship of `part` with this id.
    ///
    /// # Errors
    /// As [`Self::xml`].
    pub fn rel_by_id(&mut self, part: &str, id: &str) -> Result<Option<Relationship>, EngineError> {
        // An empty id names nothing
        if id.is_empty() {
            return Ok(None);
        }
        Ok(self.rels(part)?.into_iter().find(|r| r.id == id))
    }

    /// The relationships of `part` of one type.
    ///
    /// # Errors
    /// As [`Self::xml`].
    pub fn rels_of_type(&mut self, part: &str, kind: &str) -> Result<Vec<Relationship>, EngineError> {
        Ok(self.rels(part)?.into_iter().filter(|r| r.kind == kind).collect())
    }

    /// Drops the kept media parts (the window is hidden or idle). What a document still refers to stays alive.
    pub fn release_media(&mut self) {
        // Nothing is pinned in this cache, so this gives every byte back
        self.media.trim_to(0.0);
    }

    /// Bytes of inflated media kept now.
    #[must_use]
    pub fn media_bytes(&self) -> u64 {
        self.media.bytes()
    }
}

/// The name of a directory entry; a range past the end is cut to what is there.
fn decode_name(zip: &[u8], at: usize, len: usize) -> String {
    let from = at.min(zip.len());
    decode_utf8(zip.get(from..from.saturating_add(len).min(zip.len())).unwrap_or_default())
}

/// A ZIP64 locator before the end record that points at a ZIP64 end record.
fn has_zip64(zip: &[u8], end: usize) -> bool {
    let Some(locator) = end.checked_sub(20) else { return false };
    let record = u32_at(zip, end.saturating_sub(12)) as usize;
    u32_at(zip, locator) == 0x0706_4b50 && u32_at(zip, record) == 0x0606_4b50
}

/// Takes the compressed size and the header offset from the ZIP64 extra field when their 32-bit fields point there.
/// The declared size is not replaced: `$SRC` judges the 32-bit value, which then exceeds the part limit.
fn read_zip64(zip: &[u8], mut at: usize, len: usize, entry: &mut Entry) {
    // Nothing to do unless a field says so
    let (big_size, big_csize, big_offset) =
        (entry.usize == IN_ZIP64, entry.csize == IN_ZIP64, entry.offset == IN_ZIP64);
    if !(big_csize || big_offset) {
        return;
    }
    let u64_at = |i: usize| u64::from(u32_at(zip, i)) | (u64::from(u32_at(zip, i.saturating_add(4))) << 32);
    let end = at.saturating_add(len);
    // Records of the extra field: id, length, data
    while at.saturating_add(4) < end.min(zip.len()) {
        if u16_at(zip, at) == 1 {
            // The values present come in the order size, compressed size, offset
            let first = at.saturating_add(4);
            let csize_at = first.saturating_add(if big_size { 8 } else { 0 });
            if big_csize {
                entry.csize = u64_at(csize_at);
            }
            if big_offset {
                entry.offset = u64_at(csize_at.saturating_add(if big_csize { 8 } else { 0 }));
            }
            return;
        }
        at = at.saturating_add(4).saturating_add(u16_at(zip, at.saturating_add(2)) as usize);
    }
}
