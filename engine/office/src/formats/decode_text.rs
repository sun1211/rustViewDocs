//! Text decoding for plain-text formats (`$SRC` `formats/decode-text.ts`): byte-order marks, else strict UTF-8 with a
//! Windows-1252 fallback.

/// Code points for the bytes 0x80–0x9F; the rest equals Latin-1.
const CP1252: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{2c6}', '\u{2030}',
    '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}',
    '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}',
    '\u{17e}', '\u{178}',
];

#[must_use]
pub fn decode_cp1252(bytes: &[u8]) -> String {
    let decode = |&b: &u8| CP1252.get(usize::from(b).wrapping_sub(0x80)).copied().unwrap_or_else(|| char::from(b));
    bytes.iter().map(decode).collect()
}

/// UTF-16 as `TextDecoder` reads it: lone surrogates and an odd last byte become U+FFFD, one more BOM is dropped.
fn decode_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    // Whole 16-bit units first; an odd last byte is reported, not dropped
    let (pairs, rest) = bytes.as_chunks::<2>();
    let units = pairs.iter().map(|&p| unit(p));
    let mut out: String = char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).collect();
    // An odd last byte is one error; after an unpaired high surrogate the two are reported together
    let open = pairs.last().is_some_and(|&p| (0xd800..0xdc00).contains(&unit(p)));
    if !rest.is_empty() && !open {
        out.push('\u{fffd}');
    }
    // The mark that chose the encoding is gone; a second one is dropped as a decoder does
    out.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(out)
}

/// Decodes bytes to text, honouring byte-order marks.
#[must_use]
pub fn decode_text(bytes: &[u8]) -> String {
    // The marks select the encoding
    match bytes {
        [0xff, 0xfe, rest @ ..] => decode_utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => decode_utf16(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => {
            // A decoder drops one mark of its own, so a doubled mark leaves nothing behind
            let text = String::from_utf8_lossy(rest);
            text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned()
        }
        // Invalid UTF-8 means a legacy single-byte file
        _ => std::str::from_utf8(bytes).map_or_else(|_| decode_cp1252(bytes), str::to_owned),
    }
}
