//! ECMA-376 (MS-OFFCRYPTO) Agile and Standard encryption: the plain package inside a password-protected `.docx`,
//! `.xlsx` or `.pptx` (`$SRC` `crypto/ooxml-decrypt.ts`).

use vd_contracts::EngineError;

use super::{Aes, HashFn, hash_by_name, same, sha1, utf16le};
use crate::js;
use crate::package::cfb::CompoundFile;
use crate::package::xml::{XNode, XmlLimits, kid, kids, parse_xml};

/// Largest spin count accepted: Office uses 100,000 and a hostile file could ask for billions.
pub const MAX_SPIN: f64 = 10_000_000.0;
/// The plain bytes of one Agile segment.
const SEGMENT: usize = 4096;

fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.to_owned() }
}

fn unsupported(format: &str) -> EngineError {
    EngineError::UnsupportedFormat { format: format.to_owned(), legacy: false }
}

/// Decrypts the package of an encrypted compound file.
///
/// # Errors
/// `NeedsPassword` without a password, `WrongPassword` when the verifier does not match, `Limit` for a plain size
/// or spin count over the limit, `UnsupportedFormat` for another scheme or algorithm, `CorruptDocument` otherwise.
pub fn decrypt_ooxml(cf: &CompoundFile, password: Option<&str>, max_bytes: u64) -> Result<Vec<u8>, EngineError> {
    // Both streams must exist before the user is asked anything
    let (Some(info), Some(package)) = (cf.stream("EncryptionInfo")?, cf.stream("EncryptedPackage")?) else {
        return Err(corrupt("encryption streams"));
    };
    let Some(password) = password else { return Err(EngineError::NeedsPassword) };
    // The package starts with its plain size, of which six bytes count; checked before anything is allocated
    let Some(&[a, b, c, d, e, f, _, _]) = package.first_chunk() else { return Err(corrupt("encrypted package")) };
    let size = u64::from_le_bytes([a, b, c, d, e, f, 0, 0]);
    if size > max_bytes || size > package.len() as u64 {
        return Err(EngineError::Limit { limit: "maxPartBytes".to_owned(), value: Some(size), max: Some(max_bytes) });
    }
    let size = usize::try_from(size).map_err(|_| corrupt("encrypted package"))?;
    // The version of the descriptor picks the scheme
    let version = |at: usize| {
        info.get(at).copied().map_or(0, u16::from)
            | info.get(at.saturating_add(1)).copied().map_or(0, |b| u16::from(b) << 8)
    };
    match (version(0), version(2)) {
        (4, 4) => agile(&info, &package, password, size),
        (3 | 4, 2) => standard(&info, &package, password, size),
        _ => Err(unsupported("encryption")),
    }
}

/// Iterated password hash: H0 = H(salt + password), Hn = H(LE32(n) + Hn-1).
fn iterate(hash: HashFn, salt: &[u8], password: &str, spin: f64) -> Result<Vec<u8>, EngineError> {
    // Bounded so that a hostile file cannot stall the open
    if spin > MAX_SPIN {
        let value = Some(spin as u64);
        return Err(EngineError::Limit { limit: "spinCount".to_owned(), value, max: Some(MAX_SPIN as u64) });
    }
    let mut x = hash(&[salt, &utf16le(password)].concat());
    // A count that is not a number, or negative, iterates not at all
    let mut i = 0u32;
    while f64::from(i) < spin {
        x = hash(&[i.to_le_bytes().as_slice(), &x].concat());
        i = i.saturating_add(1);
    }
    Ok(x)
}

/// Base64 as `$SRC` reads it: anything outside the alphabet is skipped and a short last group gives fewer bytes.
fn base64(text: &str) -> Vec<u8> {
    // The alphabet in its standard order
    // Padding is just another skipped character
    let value = |c: char| match c {
        'A'..='Z' => Some(u32::from(c).wrapping_sub(u32::from('A'))),
        'a'..='z' => Some(u32::from(c).wrapping_sub(u32::from('a')).wrapping_add(26)),
        '0'..='9' => Some(u32::from(c).wrapping_sub(u32::from('0')).wrapping_add(52)),
        '+' => Some(62),
        '/' => Some(63),
        _ => None,
    };
    let (mut buffer, mut bits, mut out) = (0u32, 0u32, Vec::new());
    // Six bits a character; a byte leaves whenever eight have gathered, and leftover bits are dropped
    for v in text.chars().filter_map(value) {
        buffer = (buffer << 6) | v;
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            out.push((buffer >> bits).to_le_bytes()[0]);
        }
    }
    out
}

/// Cut to `n` bytes, or padded with `0x36` up to them.
fn fit(mut bytes: Vec<u8>, n: usize) -> Vec<u8> {
    bytes.resize(n, 0x36);
    bytes
}

fn attribute<'a>(node: &'a XNode, name: &str) -> Option<&'a str> {
    // The first attribute of that name
    node.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// A numeric attribute, or `default` when it is absent.
fn number(node: &XNode, name: &str, default: f64) -> f64 {
    attribute(node, name).map_or(default, js::to_number)
}

/// The parameters of the Agile descriptor.
struct Descriptor {
    hash: HashFn,
    data_hash: HashFn,
    key_len: usize,
    hash_size: usize,
    block_size: usize,
    spin: f64,
    salt: Vec<u8>,
    data_salt: Vec<u8>,
    verifier_input: Vec<u8>,
    verifier_hash: Vec<u8>,
    key_value: Vec<u8>,
}

/// Reads the XML after the eight header bytes of `EncryptionInfo`.
fn descriptor(info: &[u8]) -> Result<Descriptor, EngineError> {
    // The three base64 values are read last
    let text = String::from_utf8_lossy(info.get(8..).unwrap_or_default());
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let xml = parse_xml(text, XmlLimits { max_depth: 16, max_nodes: 1000 })?;
    // The key data of the package, and the first encryptor that holds a password key
    let data = kid(Some(&xml), "keyData");
    let key = kids(kid(Some(&xml), "keyEncryptors"), Some("keyEncryptor"))
        .into_iter()
        .find_map(|k| kid(Some(k), "encryptedKey"));
    let (Some(data), Some(key)) = (data, key) else { return Err(corrupt("encryption descriptor")) };
    let hash = |node| hash_by_name(attribute(node, "hashAlgorithm").unwrap_or("SHA512"));
    let (Some(key_hash), Some(data_hash)) = (hash(key), hash(data)) else {
        return Err(unsupported("encryption algorithm"));
    };
    if attribute(key, "cipherAlgorithm").unwrap_or("AES") != "AES" {
        return Err(unsupported("encryption algorithm"));
    }
    // Only the three AES key sizes can be used
    let key_len = match number(key, "keyBits", 256.0) {
        128.0 => 16,
        192.0 => 24,
        256.0 => 32,
        _ => return Err(unsupported("encryption algorithm")),
    };
    // A hash size that compares nothing would accept every password, which `$SRC` does
    let hash_size = number(key, "hashSize", 64.0);
    if hash_size.is_nan() || hash_size < 1.0 {
        return Err(corrupt("encryption hash size"));
    }
    let value = |node, name| base64(attribute(node, name).unwrap_or_default());
    Ok(Descriptor {
        hash: key_hash,
        data_hash,
        key_len,
        hash_size: hash_size as usize,
        // Only the first 16 bytes of a vector are used
        block_size: number(data, "blockSize", 16.0).clamp(0.0, 16.0) as usize,
        spin: number(key, "spinCount", 100_000.0),
        salt: value(key, "saltValue"),
        data_salt: value(data, "saltValue"),
        verifier_input: value(key, "encryptedVerifierHashInput"),
        verifier_hash: value(key, "encryptedVerifierHashValue"),
        key_value: value(key, "encryptedKeyValue"),
    })
}

/// Agile encryption: an XML descriptor and AES-CBC over segments of 4096 bytes.
fn agile(info: &[u8], package: &[u8], password: &str, size: usize) -> Result<Vec<u8>, EngineError> {
    let d = descriptor(info)?;
    // One derived key per purpose, from the block keys of MS-OFFCRYPTO 2.3.4.13
    let base = iterate(d.hash, &d.salt, password, d.spin)?;
    let derive = |block: [u8; 8]| {
        Aes::new(&fit((d.hash)(&[base.as_slice(), &block].concat()), d.key_len))
            .ok_or_else(|| unsupported("encryption algorithm"))
    };
    let k1 = derive([0xfe, 0xa7, 0xd2, 0x76, 0x3b, 0x4b, 0x9e, 0x79])?;
    let k2 = derive([0xd7, 0xaa, 0x0f, 0x6d, 0x30, 0x61, 0x34, 0x4e])?;
    let k3 = derive([0x14, 0x6e, 0x0b, 0xe7, 0xab, 0xac, 0xd0, 0xd6])?;
    // The password is right when the hash of the decrypted input is the decrypted hash
    let input = k1.cbc_decrypt(&d.salt, &d.verifier_input);
    let stored = k2.cbc_decrypt(&d.salt, &d.verifier_hash);
    let computed = (d.hash)(input.get(..d.salt.len()).unwrap_or(&input));
    let cut = |v: &[u8]| v.get(..d.hash_size).unwrap_or(v).to_vec();
    if !same(&cut(&computed), &cut(&stored)) {
        return Err(EngineError::WrongPassword);
    }
    // The key of the package itself
    let secret = k3.cbc_decrypt(&d.salt, &d.key_value);
    let secret = secret.get(..d.key_len).unwrap_or(&secret);
    let secret = Aes::new(secret).ok_or_else(|| unsupported("encryption algorithm"))?;
    let mut out = vec![0; size];
    // Each segment has its own vector: the hash of the salt and the segment number
    let segments = package.get(8..).unwrap_or_default().chunks(SEGMENT);
    for (number, (plain, cipher)) in (0u32..).zip(out.chunks_mut(SEGMENT).zip(segments)) {
        let mut iv = fit((d.data_hash)(&[d.data_salt.as_slice(), &number.to_le_bytes()].concat()), d.block_size);
        iv.resize(16, 0);
        let decrypted = secret.cbc_decrypt(&iv, cipher);
        plain.iter_mut().zip(decrypted).for_each(|(to, from)| *to = from);
    }
    Ok(out)
}

/// Standard encryption: a binary header, SHA-1 and AES-ECB.
fn standard(info: &[u8], package: &[u8], password: &str, size: usize) -> Result<Vec<u8>, EngineError> {
    let byte = |at: usize| info.get(at).copied().unwrap_or(0);
    let u32_at = |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|i| byte(at.saturating_add(i))));
    let slice = |from: usize, to: usize| info.get(from.min(info.len())..to.min(info.len())).unwrap_or_default();
    // The header follows the flags and its own size; the key size in bits is 16 bytes into it
    let header_size = u32_at(8) as usize;
    let key_bits = Some(u32_at(28)).filter(|&v| v != 0).unwrap_or(128);
    let v = header_size.saturating_add(12);
    let at = |offset: usize| v.saturating_add(offset);
    let (salt, verifier, stored) = (slice(at(4), at(20)), slice(at(20), at(36)), slice(at(40), at(72)));
    // Key derivation of MS-OFFCRYPTO 2.3.4.7: 50,000 SHA-1 rounds, then the two padded hashes
    let last = sha1(&[iterate(sha1, salt, password, 50_000.0)?.as_slice(), &[0; 4]].concat());
    let padded = |pad: u8| sha1(&(0..64).map(|i| pad ^ last.get(i).copied().unwrap_or(0)).collect::<Vec<u8>>());
    let key = [padded(0x36), padded(0x5c)].concat();
    let key = key.get(..(key_bits as usize) / 8).unwrap_or(&key);
    let aes = Aes::new(key).ok_or_else(|| unsupported("encryption algorithm"))?;
    // The SHA-1 of the decrypted verifier equals the decrypted verifier hash
    let stored = aes.ecb_decrypt(stored);
    if !same(&sha1(&aes.ecb_decrypt(verifier)), stored.get(..20).unwrap_or(&stored)) {
        return Err(EngineError::WrongPassword);
    }
    // The whole package in one pass, then cut to its size
    let end = size.div_ceil(16).saturating_mul(16).saturating_add(8).min(package.len());
    let mut out = aes.ecb_decrypt(package.get(8..end).unwrap_or_default());
    out.truncate(size);
    Ok(out)
}
