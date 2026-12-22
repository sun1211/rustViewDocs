//! A minimal ZIP central-directory reader, only for routing by part name (`$SRC` `formats/zip-directory.ts`).
//! Nothing is extracted; bytes past the end read as zero.

/// Little-endian 16 bits at `at`.
fn u16_at(bytes: &[u8], at: usize) -> u32 {
    let byte = |i: usize| u32::from(bytes.get(at.saturating_add(i)).copied().unwrap_or(0));
    byte(0) | (byte(1) << 8)
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u16_at(bytes, at) | (u16_at(bytes, at.saturating_add(2)) << 16)
}

/// `TextDecoder` drops a leading byte-order mark.
fn decode(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned()
}

/// Entry names of the central directory; `None` when there is no valid directory.
#[must_use]
pub fn list_zip_names(bytes: &[u8], max_entries: usize) -> Option<Vec<String>> {
    // The end-of-directory record sits within the last 22 bytes plus a comment of at most 65,535
    let last = bytes.len().checked_sub(22)?;
    let first = last.saturating_sub(65_535);
    // The last match of the signature "PK\x05\x06" is the real one
    let end_record = (first..=last).rev().find(|&i| u32_at(bytes, i) == 0x0605_4b50)?;
    let count = u16_at(bytes, end_record.saturating_add(10)) as usize;
    let mut at = u32_at(bytes, end_record.saturating_add(16)) as usize;
    let mut names = Vec::new();
    // Each entry is a 46-byte header, then name, extra field and comment
    for _ in 0..count.min(max_entries) {
        // A bad signature or a truncated header ends the walk and keeps the names read so far
        if at.saturating_add(46) > bytes.len() || u32_at(bytes, at) != 0x0201_4b50 {
            return (!names.is_empty()).then_some(names);
        }
        let name_len = u16_at(bytes, at.saturating_add(28)) as usize;
        let extra_len = u16_at(bytes, at.saturating_add(30)) as usize;
        let comment_len = u16_at(bytes, at.saturating_add(32)) as usize;
        let name_at = at.saturating_add(46);
        names.push(decode(bytes.get(name_at..name_at.saturating_add(name_len))?));
        at = name_at.saturating_add(name_len).saturating_add(extra_len).saturating_add(comment_len);
    }
    Some(names)
}

/// The first entry when it is named `name` and stored uncompressed, such as ODF's `mimetype`.
#[must_use]
pub fn read_stored_entry<'a>(bytes: &'a [u8], name: &str) -> Option<&'a [u8]> {
    // Local headers start with "PK\x03\x04"
    if u32_at(bytes, 0) != 0x0403_4b50 {
        return None;
    }
    let (method, size) = (u16_at(bytes, 8), u32_at(bytes, 18) as usize);
    let (name_len, extra_len) = (u16_at(bytes, 26) as usize, u16_at(bytes, 28) as usize);
    let entry = bytes.get(30..30usize.saturating_add(name_len).min(bytes.len()))?;
    // Only a stored first entry of a small size is read
    if decode(entry) != name || method != 0 || size > 256 {
        return None;
    }
    // Like `subarray`: a range past the end is cut to the bytes there are
    let from = 30usize.saturating_add(name_len).saturating_add(extra_len).min(bytes.len());
    bytes.get(from..from.saturating_add(size).min(bytes.len()))
}
