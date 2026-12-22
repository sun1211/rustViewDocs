//! Fonts embedded in documents: Word's obfuscated `.odttf` parts and PowerPoint's `.fntdata` parts
//! (`$SRC` `fonts/embedded.ts`).

/// Largest embedded font accepted, in bytes; bigger parts are skipped.
pub const MAX_EMBEDDED_FONT_BYTES: usize = 32 * 1024 * 1024;

/// The key of an obfuscated font: the GUID's 32 hex digits, without braces and dashes, read as bytes in reverse.
#[must_use]
pub fn font_key(guid: &str) -> Option<[u8; 16]> {
    // Separators are dropped before counting
    let digits: Vec<char> = guid.chars().filter(|c| !matches!(c, '{' | '}' | '-')).collect();
    if digits.len() != 32 {
        return None;
    }
    let mut key = [0; 16];
    // Pair i of the digits lands at position 15 - i
    for (to, pair) in key.iter_mut().rev().zip(digits.as_chunks::<2>().0) {
        let [high, low] = [pair[0].to_digit(16)?, pair[1].to_digit(16)?];
        *to = u8::try_from(high.wrapping_mul(16).wrapping_add(low)).ok()?;
    }
    Some(key)
}

/// Undoes the obfuscation of ECMA-376 Part 1 §17.8.1: the first 32 bytes are XORed with the key, twice over.
#[must_use]
pub fn deobfuscate_font(bytes: &[u8], key: &[u8; 16]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    // Its own inverse
    for (byte, k) in out.iter_mut().take(32).zip(key.iter().cycle()) {
        *byte ^= k;
    }
    out
}

/// Whether the bytes start like a TrueType or OpenType font or collection.
fn is_sfnt(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && matches!(bytes.first_chunk::<4>(), Some([0, 1, 0, 0] | b"OTTO" | b"true" | b"typ1" | b"ttcf"))
}

/// The font inside a `.fntdata` part: an uncompressed Embedded OpenType blob or a plain font. `MicroType` Express
/// compressed data has no plain font inside and gives `None`.
#[must_use]
pub fn embedded_sfnt(part: &[u8]) -> Option<&[u8]> {
    // The EOT header has its magic number at byte 34
    if part.len() >= 82 && part.get(34..36) == Some(&[0x4c, 0x50]) {
        let u32_at = |at: usize| part.get(at..)?.first_chunk::<4>().map(|b| u32::from_le_bytes(*b) as usize);
        let (size, font_size, version) = (u32_at(0)?, u32_at(4)?, u32_at(8)?);
        if !matches!(version, 0x0001_0000 | 0x0002_0001 | 0x0002_0002) {
            return None;
        }
        if font_size < 12 || size < font_size.saturating_add(82) || size > part.len() {
            return None;
        }
        // The font is the last bytes of the structure
        return part.get(size.saturating_sub(font_size)..size).filter(|font| is_sfnt(font));
    }
    is_sfnt(part).then_some(part)
}
