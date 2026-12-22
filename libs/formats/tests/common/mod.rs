//! Builders for the detection tests.

/// A ZIP of stored entries: local headers, then the central directory. Checksums are not read by the router.
pub fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    // The directory is built beside the entries and appended at the end
    // Only the fields the router reads carry values
    // End record: entry count twice, directory size and offset
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, data) in entries {
        let offset = out.len() as u32;
        let size = (data.len() as u32).to_le_bytes();
        let name_len = (name.len() as u16).to_le_bytes();
        out.extend([b'P', b'K', 3, 4]);
        // Version 20, no flags, method 0 (stored), no time or date; then the checksum
        out.extend([20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend([0; 4]);
        out.extend(size);
        out.extend(size);
        out.extend(name_len);
        out.extend([0, 0]);
        out.extend(name.as_bytes());
        out.extend(*data);
        directory.extend([b'P', b'K', 1, 2]);
        directory.extend([0; 16]);
        directory.extend(size);
        directory.extend(size);
        directory.extend(name_len);
        directory.extend([0; 12]);
        directory.extend(offset.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let (at, len) = (out.len() as u32, directory.len() as u32);
    let count = (entries.len() as u16).to_le_bytes();
    out.extend(directory);
    out.extend([b'P', b'K', 5, 6, 0, 0, 0, 0]);
    out.extend(count);
    out.extend(count);
    out.extend(len.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// A ZIP holding these parts.
pub fn parts(names: &[&str]) -> Vec<u8> {
    zip(&names.iter().map(|n| (*n, b"<x/>".as_slice())).collect::<Vec<_>>())
}

/// An OLE header with a UTF-16LE stream name where the directory would list it.
pub fn ole(stream: &str) -> Vec<u8> {
    // Signature first, the name half way in
    let mut bytes = vec![0; 1024];
    bytes[..8].copy_from_slice(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    for (i, unit) in stream.encode_utf16().enumerate() {
        bytes[512 + i * 2..514 + i * 2].copy_from_slice(&unit.to_le_bytes());
    }
    bytes
}
