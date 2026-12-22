//! Legacy encryption of Word and Excel 97-2003 files (`$SRC` `crypto/rc4.ts`): RC4 (MD5 key derivation), RC4
//! CryptoAPI (SHA-1, 40 to 128 bits) and Word's XOR obfuscation. The password is checked against the stored verifier
//! before anything is decrypted, so a wrong one never gives a garbled document.
//! Specifications: [MS-OFFCRYPTO] 2.3.5-2.3.7, [MS-DOC] 2.2.6, [MS-XLS] 2.2.10.

use vd_contracts::EngineError;

use super::{md5, rc4_apply, same, sha1};

/// Longest password the RC4 schemes consider, in UTF-16 code units.
const MAX_PASSWORD_UNITS: usize = 255;
/// XOR obfuscation uses at most this many single-byte characters.
const MAX_XOR_PASSWORD: usize = 15;

/// A verified cipher.
#[derive(Clone, Debug)]
pub enum LegacyCipher {
    /// RC4 and RC4 CryptoAPI: a key per block; `header_end` is where the encryption header ends.
    Rc4 { base: Vec<u8>, key_len: Option<usize>, header_end: usize },
    /// Word's XOR obfuscation.
    Xor([u8; 16]),
}

impl LegacyCipher {
    /// The RC4 key of a block.
    fn block_key(base: &[u8], key_len: Option<usize>, block: u32) -> Vec<u8> {
        // The block number is appended little-endian
        let data = [base, &block.to_le_bytes()].concat();
        // RC4 takes the whole MD5; CryptoAPI cuts the SHA-1 to the key size and pads a 40-bit key to 128 bits
        match key_len {
            None => md5(&data),
            Some(len) => {
                let mut key = sha1(&data);
                key.truncate(len);
                if len == 5 {
                    key.resize(16, 0);
                }
                key
            }
        }
    }
}

fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.to_owned() }
}

fn unsupported(format: &str) -> EngineError {
    EngineError::UnsupportedFormat { format: format.to_owned(), legacy: false }
}

/// The password as UTF-16LE, cut to the schemes' limit as Office cuts it.
fn password_bytes(password: &str) -> Vec<u8> {
    password.encode_utf16().take(MAX_PASSWORD_UNITS).flat_map(u16::to_le_bytes).collect()
}

/// An untrusted header: every read past the end is an error.
#[derive(Clone, Copy)]
struct Header<'a>(&'a [u8]);

impl<'a> Header<'a> {
    fn slice(self, at: usize, len: usize) -> Result<&'a [u8], EngineError> {
        // The whole field must be inside
        let found = at.checked_add(len).and_then(|end| self.0.get(at..end));
        found.ok_or_else(|| corrupt("encryption header"))
    }

    fn u16(self, at: usize) -> Result<u16, EngineError> {
        let bytes = self.slice(at, 2)?.first_chunk().copied();
        bytes.map(u16::from_le_bytes).ok_or_else(|| corrupt("encryption header"))
    }

    fn u32(self, at: usize) -> Result<u32, EngineError> {
        let bytes = self.slice(at, 4)?.first_chunk().copied();
        bytes.map(u32::from_le_bytes).ok_or_else(|| corrupt("encryption header"))
    }
}

/// Decrypts the verifier and its hash with one keystream and compares.
fn verify(key: &[u8], verifier: &[u8], stored: &[u8], hash: fn(&[u8]) -> Vec<u8>) -> Result<(), EngineError> {
    let mut both = [verifier, stored].concat();
    rc4_apply(key, &mut both);
    // Both halves come from block 0
    let (verifier, stored) = both.split_at_checked(verifier.len()).unwrap_or_default();
    if same(&hash(verifier), stored) { Ok(()) } else { Err(EngineError::WrongPassword) }
}

/// Reads an RC4 or RC4 CryptoAPI header that starts, with its version, at `at`, and checks the password. Word keeps
/// it at the start of the Table stream, Excel inside `FILEPASS`.
///
/// # Errors
/// `WrongPassword`, `CorruptDocument` for a short or inconsistent header, `UnsupportedFormat` for another scheme.
pub fn open_rc4(buffer: &[u8], at: usize, password: &str) -> Result<LegacyCipher, EngineError> {
    // The version decides the layout
    let header = Header(buffer);
    let from = |offset: usize| at.saturating_add(offset);
    let (major, minor) = (header.u16(at)?, header.u16(from(2))?);
    // RC4 (1.1): salt, encrypted verifier and its encrypted MD5 hash
    if (major, minor) == (1, 1) {
        let fields = header.slice(from(4), 48)?;
        let (salt, rest) = fields.split_at_checked(16).unwrap_or_default();
        let (verifier, stored) = rest.split_at_checked(16).unwrap_or_default();
        // The key base: MD5 of sixteen times five bytes of the password hash and the salt
        let first = md5(&password_bytes(password));
        let five = first.get(..5).unwrap_or(&first);
        let mut base = md5(&[five, salt].concat().repeat(16));
        base.truncate(5);
        verify(&LegacyCipher::block_key(&base, None, 0), verifier, stored, md5)?;
        return Ok(LegacyCipher::Rc4 { base, key_len: None, header_end: from(52) });
    }
    if (2..=4).contains(&major) && minor == 2 {
        return open_cryptoapi(header, at, password);
    }
    Err(unsupported("encryption-version"))
}

/// RC4 CryptoAPI (2.2, 3.2, 4.2): flags, header size, header, then the verifier.
fn open_cryptoapi(header: Header, at: usize, password: &str) -> Result<LegacyCipher, EngineError> {
    // The key base: SHA-1 of salt and password
    let from = |offset: usize| at.saturating_add(offset);
    let flags = header.u32(from(4))?;
    // External and AES providers are other schemes
    if flags & 0x10 != 0 {
        return Err(unsupported("encryption-external"));
    }
    if flags & 0x20 != 0 {
        return Err(unsupported("encryption-aes-legacy"));
    }
    let size = header.u32(from(8))? as usize;
    if size < 32 || from(12).saturating_add(size) > header.0.len() {
        return Err(corrupt("encryption header size"));
    }
    // Only RC4 with SHA-1; zero leaves the default
    if !matches!(header.u32(from(20))?, 0 | 0x6801) {
        return Err(unsupported("encryption-algorithm"));
    }
    if !matches!(header.u32(from(24))?, 0 | 0x8004) {
        return Err(unsupported("encryption-hash"));
    }
    // The key size in bits: 0 means 40, else 40 to 128 in whole bytes
    let bits = Some(header.u32(from(28))?).filter(|&b| b != 0).unwrap_or(40);
    if !(40..=128).contains(&bits) || !bits.is_multiple_of(8) {
        return Err(unsupported("encryption-key-size"));
    }
    // The verifier follows the header: salt size, salt, verifier, hash size, hash
    let v = from(12).saturating_add(size);
    let after = |offset: usize| v.saturating_add(offset);
    // A field cut off by the end counts as a wrong value, so each keeps its own error
    if header.u32(v).ok() != Some(16) {
        return Err(corrupt("encryption salt size"));
    }
    if header.u32(after(36)).ok() != Some(20) {
        return Err(unsupported("encryption-verifier-hash"));
    }
    let (salt, verifier, stored) =
        (header.slice(after(4), 16)?, header.slice(after(20), 16)?, header.slice(after(40), 20)?);
    let base = sha1(&[salt, &password_bytes(password)].concat());
    let key_len = Some(bits as usize / 8);
    verify(&LegacyCipher::block_key(&base, key_len, 0), verifier, stored, sha1)?;
    Ok(LegacyCipher::Rc4 { base, key_len, header_end: after(60) })
}

/// Decrypts byte ranges `start..end` of a stream in place. The RC4 keystream restarts every `block_size` bytes with
/// that block's key and runs over the whole stream; XOR leaves zeros and bytes equal to the array element.
pub fn decrypt_ranges(data: &mut [u8], cipher: &LegacyCipher, block_size: usize, ranges: &[(usize, usize)]) {
    // A block size of 0 is taken as 1
    // Empty ranges are dropped before sorting
    let block_size = block_size.max(1);
    match cipher {
        LegacyCipher::Xor(array) => {
            // Positional: the array element is picked by the stream offset
            for &(start, end) in ranges {
                let end = end.min(data.len());
                for (at, byte) in data.iter_mut().enumerate().take(end).skip(start) {
                    let element = array.get(at % 16).copied().unwrap_or(0);
                    if *byte != 0 && *byte != element {
                        *byte ^= element;
                    }
                }
            }
        }
        LegacyCipher::Rc4 { base, key_len, .. } => {
            let mut sorted: Vec<(usize, usize)> = ranges.iter().copied().filter(|(s, e)| e > s).collect();
            sorted.sort_by_key(|&(start, _)| start);
            let (mut current, mut stream) = (None, vec![0; block_size]);
            // Ranges in order, the keystream of each block they touch made once
            for (start, end) in sorted {
                let end = end.min(data.len());
                for (at, byte) in data.iter_mut().enumerate().take(end).skip(start) {
                    let block = at.checked_div(block_size).unwrap_or(0);
                    if current != Some(block) {
                        current = Some(block);
                        stream.fill(0);
                        rc4_apply(&LegacyCipher::block_key(base, *key_len, block as u32), &mut stream);
                    }
                    *byte ^= stream.get(at.checked_rem(block_size).unwrap_or(0)).copied().unwrap_or(0);
                }
            }
        }
    }
}

// ---- Word XOR obfuscation ([MS-OFFCRYPTO] 2.3.7.1-2.3.7.4) ----------------------------------------------------

const PAD_ARRAY: [u8; 15] = [0xbb, 0xff, 0xff, 0xba, 0xff, 0xff, 0xb9, 0x80, 0x00, 0xbe, 0x0f, 0x00, 0xbf, 0x0f, 0x00];
const INITIAL_CODE: [u16; 15] = [
    0xe1f0, 0x1d0f, 0xcc9c, 0x84c0, 0x110c, 0x0e10, 0xf1ce, 0x313e, 0x1872, 0xe139, 0xd40f, 0x84f9, 0x280c, 0xa96a,
    0x4ec3,
];
#[rustfmt::skip]
const XOR_MATRIX: [u16; 105] = [
    0xaefc, 0x4dd9, 0x9bb2, 0x2745, 0x4e8a, 0x9d14, 0x2a09, 0x7b61, 0xf6c2, 0xfda5, 0xeb6b, 0xc6f7, 0x9dcf, 0x2bbf, 0x4563,
    0x8ac6, 0x05ad, 0x0b5a, 0x16b4, 0x2d68, 0x5ad0, 0x0375, 0x06ea, 0x0dd4, 0x1ba8, 0x3750, 0x6ea0, 0xdd40, 0xd849, 0xa0b3,
    0x5147, 0xa28e, 0x553d, 0xaa7a, 0x44d5, 0x6f45, 0xde8a, 0xad35, 0x4a4b, 0x9496, 0x390d, 0x721a, 0xeb23, 0xc667, 0x9cef,
    0x29ff, 0x53fe, 0xa7fc, 0x5fd9, 0x47d3, 0x8fa6, 0x0f6d, 0x1eda, 0x3db4, 0x7b68, 0xf6d0, 0xb861, 0x60e3, 0xc1c6, 0x93ad,
    0x377b, 0x6ef6, 0xddec, 0x45a0, 0x8b40, 0x06a1, 0x0d42, 0x1a84, 0x3508, 0x6a10, 0xaa51, 0x4483, 0x8906, 0x022d, 0x045a,
    0x08b4, 0x1168, 0x76b4, 0xed68, 0xcaf1, 0x85c3, 0x1ba7, 0x374e, 0x6e9c, 0x3730, 0x6e60, 0xdcc0, 0xa9a1, 0x4363, 0x86c6,
    0x1dad, 0x3331, 0x6662, 0xccc4, 0x89a9, 0x0373, 0x06e6, 0x0dcc, 0x1021, 0x2042, 0x4084, 0x8108, 0x1231, 0x2462, 0x48c4,
];

/// `CreateXorKey_Method1`: the length's initial code, folded with a matrix entry for each set bit of each character.
fn xor_key(password: &[u8]) -> u16 {
    // Bit 6 of the shifted character selects the matrix entry
    let mut key = INITIAL_CODE.get(password.len().wrapping_sub(1)).copied().unwrap_or(0);
    let mut current = 0x68usize;
    // Last character first, seven bits each
    for &byte in password.iter().rev() {
        let mut character = byte;
        for _ in 0..7 {
            if character & 0x40 != 0 {
                key ^= XOR_MATRIX.get(current).copied().unwrap_or(0);
            }
            character = character.wrapping_shl(1);
            current = current.wrapping_sub(1);
        }
    }
    key
}

/// `CreatePasswordVerifier_Method1`: characters from last to first, then the length, rotated into 15 bits.
fn verifier_method1(password: &[u8]) -> u16 {
    // The constant is part of the format
    let length = password.len().to_le_bytes()[0];
    // Rotate left by one within 15 bits, then XOR the byte
    let value = password
        .iter()
        .rev()
        .chain([&length])
        .fold(0u16, |v, &byte| (((v & 0x4000) >> 14) | (v.wrapping_shl(1) & 0x7fff)) ^ u16::from(byte));
    value ^ 0xce4b
}

/// `CreatePasswordVerifier_Method2`: the value Word stores in `FibBase.lKey`.
#[must_use]
pub fn xor_verifier(password: &[u8]) -> u32 {
    // The key in the high half
    (u32::from(xor_key(password)) << 16) | u32::from(verifier_method1(password))
}

/// `CreateXorArray_Method2`: the 16 bytes XORed over the streams.
#[must_use]
pub fn xor_array(password: &[u8]) -> [u8; 16] {
    let [low, high] = xor_key(password).to_le_bytes();
    let mut array = [0u8; 16];
    // The password, then the pad bytes
    for (to, &from) in array.iter_mut().zip(password.iter().chain(PAD_ARRAY.iter())) {
        *to = from;
    }
    // Each byte XORed with one half of the key and rotated right by one
    for (at, byte) in array.iter_mut().enumerate() {
        *byte = (*byte ^ if at % 2 == 1 { high } else { low }).rotate_right(1);
    }
    array
}

/// The single-byte forms of a password that the scheme tries: Latin-1, then "low byte, or high byte if that is zero".
fn xor_candidates(password: &str) -> Vec<Vec<u8>> {
    // Characters above U+00FF leave only the folded form
    let latin: Option<Vec<u8>> = password.chars().take(MAX_XOR_PASSWORD).map(|c| u8::try_from(c).ok()).collect();
    let folded: Vec<u8> = password
        .encode_utf16()
        .take(MAX_XOR_PASSWORD)
        .map(|unit| {
            let [low, high] = unit.to_le_bytes();
            if low == 0 { high } else { low }
        })
        .collect();
    let mut out: Vec<Vec<u8>> = latin.into_iter().collect();
    // The second form only when it differs; an empty password has no form
    if !out.contains(&folded) {
        out.push(folded);
    }
    out.retain(|p| !p.is_empty());
    out
}

/// Checks a password against Word's XOR verifier and returns the obfuscation array.
///
/// # Errors
/// `WrongPassword` when no form of the password matches.
pub fn open_xor(verifier: u32, password: &str) -> Result<LegacyCipher, EngineError> {
    let found = xor_candidates(password).into_iter().find(|p| xor_verifier(p) == verifier);
    found.map(|p| LegacyCipher::Xor(xor_array(&p))).ok_or(EngineError::WrongPassword)
}
