//! The standard security handler, revisions 2–6 (ISO 32000-2 §7.6): RC4 40–128 bit, AES-128 (AESV2) and AES-256
//! (AESV3). Read side only: the viewer decrypts, it never encrypts. The password stays in this call (never stored).
// Ported: $SRC packages/engine-ts/src/pdf/crypt.ts
// Engine: $PDFCRAFT crypt::SecurityHandler::open / decrypt_string / decrypt_stream, hayro-syntax crypto/*, cos
// security.rs (what the spec exempts from decryption)

use vd_contracts::EngineError;
use vd_engine_base::crypto::{Aes, md5, rc4_apply, sha256, sha384, sha512};
use vd_engine_base::js;

use crate::objects::{PdfDict, PdfObj, entry};

/// The 32-byte password padding string (ISO 32000-2 Algorithm 2, step a).
const PAD: [u8; 32] = [
    0x28, 0xbf, 0x4e, 0x5e, 0x4e, 0x75, 0x8a, 0x41, 0x64, 0x00, 0x4e, 0x56, 0xff, 0xfa, 0x01, 0x08, 0x2e, 0x2e, 0x00,
    0xb6, 0xd0, 0x68, 0x3e, 0x80, 0x2f, 0x0c, 0xa9, 0xfe, 0x64, 0x53, 0x69, 0x7a,
];

/// How strings or streams are encrypted.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Method {
    None,
    Rc4,
    AesV2,
    AesV3,
}

/// A handler that has authenticated a password and can decrypt objects. No `Debug`: it holds the file key.
pub struct SecurityHandler {
    file_key: Vec<u8>,
    streams: Method,
    strings: Method,
    encrypt_metadata: bool,
}

/// What the key derivation of revisions 2–4 reads from the file.
struct Legacy<'a> {
    revision: f64,
    /// Key length in bytes.
    length: usize,
    owner: &'a [u8],
    user: &'a [u8],
    permissions: i32,
    first_id: &'a [u8],
    encrypt_metadata: bool,
}

impl SecurityHandler {
    /// Authenticates `password` (empty when `None`) against the `/Encrypt` dictionary. Errors: needs a password (none
    /// given and the empty one fails), wrong password, or unsupported (a handler other than the standard one).
    pub fn open(dict: &PdfDict, id0: &[u8], password: Option<&str>) -> Result<Self, EngineError> {
        let unsupported = |format: String| EngineError::UnsupportedFormat { format, legacy: false };
        // 1. Only the standard handler is supported
        let filter = entry(dict, "Filter").as_name();
        if filter != Some("Standard") {
            return Err(unsupported(format!("pdf-encryption-{}", filter.unwrap_or("unknown"))));
        }
        let number = |key: &str| entry(dict, key).number();
        let v = number("V").unwrap_or(0.0);
        let r = number("R").unwrap_or(0.0);
        if !(1.0..=5.0).contains(&v) || !(2.0..=6.0).contains(&r) {
            let (v, r) = (js::number_to_string(v), js::number_to_string(r));
            return Err(unsupported(format!("pdf-encryption-v{v}-r{r}")));
        }
        let bytes_of = |key: &str| entry(dict, key).as_string().unwrap_or_default();
        let (o, u) = (bytes_of("O"), bytes_of("U"));
        let encrypt_metadata = !matches!(entry(dict, "EncryptMetadata"), PdfObj::Bool(false));
        // 2. Ciphers for streams and strings: from the crypt filters for V4 and V5, RC4 for older versions
        let (streams, strings) = if v >= 4.0 { crypt_filters(dict) } else { (Method::Rc4, Method::Rc4) };
        // 3. Authenticate: revisions 5 and 6 use SHA-based hashes; 2–4 use MD5 and RC4
        let given = password.unwrap_or("");
        let key = if r >= 5.0 {
            auth_r56(r, given, o, u, bytes_of("OE"), bytes_of("UE"))?
        } else {
            // Key length in bytes: 5 for R2, otherwise /Length (V4 is always 128 bits)
            let length = if r == 2.0 {
                5
            } else if v >= 4.0 {
                16
            } else {
                (number("Length").unwrap_or(40.0) / 8.0).floor().clamp(5.0, 16.0) as usize
            };
            let permissions = js::to_i32(number("P").unwrap_or(0.0).trunc());
            let legacy =
                Legacy { revision: r, length, owner: o, user: u, permissions, first_id: id0, encrypt_metadata };
            auth_r234(&legacy, given)
        };
        // 4. Failure: with no password the user must be asked; with a password it was wrong
        match key {
            Some(file_key) => Ok(Self { file_key, streams, strings, encrypt_metadata }),
            None if given.is_empty() => Err(EngineError::NeedsPassword),
            None => Err(EngineError::WrongPassword),
        }
    }

    /// False when the file leaves its metadata stream in clear.
    #[must_use]
    pub fn encrypt_metadata(&self) -> bool {
        self.encrypt_metadata
    }

    /// Decrypts a string of object `num gen_num`.
    #[must_use]
    pub fn decrypt_string(&self, num: i64, gen_num: i64, data: &[u8]) -> Vec<u8> {
        self.run(self.strings, num, gen_num, data)
    }

    /// Decrypts the raw bytes of a stream of object `num gen_num`.
    #[must_use]
    pub fn decrypt_stream(&self, num: i64, gen_num: i64, data: &[u8]) -> Vec<u8> {
        self.run(self.streams, num, gen_num, data)
    }

    /// Applies one cipher with the per-object key.
    fn run(&self, method: Method, num: i64, gen_num: i64, data: &[u8]) -> Vec<u8> {
        if method == Method::None {
            return data.to_vec();
        }
        // AESV3 uses the file key itself; the others derive a key from the object and generation numbers
        let mut key = self.file_key.clone();
        if method != Method::AesV3 {
            // Algorithm 1: three low bytes of the number, two of the generation, "sAlT" for AES
            let n = num.to_le_bytes();
            let g = gen_num.to_le_bytes();
            let mut seed = self.file_key.clone();
            seed.extend_from_slice(&[n[0], n[1], n[2], g[0], g[1]]);
            if method == Method::AesV2 {
                seed.extend_from_slice(b"sAlT");
            }
            key = md5(&seed);
            key.truncate(self.file_key.len().saturating_add(5).min(16));
        }
        if method == Method::Rc4 {
            let mut out = data.to_vec();
            rc4_apply(&key, &mut out);
            return out;
        }
        // AES-CBC: the first 16 bytes are the IV. A key of the wrong size (a nonsense dictionary) yields nothing
        let (Some((iv, cipher)), Some(aes)) = (data.split_at_checked(16), Aes::new(&key)) else { return Vec::new() };
        if data.len() < 32 {
            return Vec::new();
        }
        let mut plain = aes.cbc_decrypt(iv, cipher);
        // PKCS#5 padding is removed; a malformed pad keeps the whole plaintext
        let pad = usize::from(plain.last().copied().unwrap_or(0));
        if (1..=16).contains(&pad) && pad <= plain.len() {
            plain.truncate(plain.len().saturating_sub(pad));
        }
        plain
    }
}

/// The stream and string methods named by /StmF, /StrF and /CF (V4 and V5).
fn crypt_filters(dict: &PdfDict) -> (Method, Method) {
    let filters = match entry(dict, "CF") {
        PdfObj::Dict(cf) => Some(cf),
        _ => None,
    };
    // A crypt-filter name maps to a method through /CF; Identity (or no name) leaves data as it is
    let method_of = |key: &str| {
        let Some(name) = entry(dict, key).as_name().filter(|n| *n != "Identity") else { return Method::None };
        let method = match filters.and_then(|cf| cf.get(name)) {
            Some(PdfObj::Dict(filter)) => entry(filter, "CFM").as_name(),
            _ => None,
        };
        // V2 is RC4; AESV2 is AES-128 and AESV3 is AES-256, both in CBC mode
        match method {
            Some("V2") => Method::Rc4,
            Some("AESV2") => Method::AesV2,
            Some("AESV3") => Method::AesV3,
            _ => Method::None,
        }
    };
    // Streams and strings may name different filters
    (method_of("StmF"), method_of("StrF"))
}

/// Truncates to 32 bytes and fills with the standard padding string.
fn pad_password(password: &[u8]) -> Vec<u8> {
    password.iter().chain(&PAD).take(32).copied().collect()
}

/// Password bytes for revisions 2–4: Latin-1 where possible (PDFDocEncoding), else the UTF-8 of the whole password.
fn legacy_password(password: &str) -> Vec<u8> {
    let latin: Option<Vec<u8>> = password.chars().map(|c| u8::try_from(u32::from(c)).ok()).collect();
    pad_password(&latin.unwrap_or_else(|| password.as_bytes().to_vec()))
}

/// The key bytes XORed with a pass number.
fn xored(key: &[u8], pass: u8) -> Vec<u8> {
    key.iter().map(|b| b ^ pass).collect()
}

/// RC4 of a copy of `data`.
fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    rc4_apply(key, &mut out);
    out
}

/// Algorithm 2: the file key from the (padded) user password.
fn file_key_r234(p: &Legacy, padded_user: &[u8]) -> Vec<u8> {
    // Hash: padded password, /O, /P little-endian, the first file ID, and 0xFFFFFFFF when metadata is clear (R4)
    let mut seed = padded_user.to_vec();
    seed.extend(p.owner.iter().take(32));
    seed.extend_from_slice(&p.permissions.to_le_bytes());
    seed.extend_from_slice(p.first_id);
    if p.revision >= 4.0 && !p.encrypt_metadata {
        seed.extend_from_slice(&[0xff; 4]);
    }
    let mut hash = md5(&seed);
    // R3 and later strengthen the key with 50 more hashes of its first bytes
    if p.revision >= 3.0 {
        for _ in 0..50 {
            hash.truncate(p.length);
            hash = md5(&hash);
        }
    }
    // The key is the first `length` bytes
    hash.truncate(p.length);
    hash
}

/// True when the first `n` bytes of both exist and are equal, compared without stopping early.
fn same(a: &[u8], b: &[u8], n: usize) -> bool {
    // A value shorter than asked for never matches
    match (a.get(..n), b.get(..n)) {
        (Some(a), Some(b)) => a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b)) == 0,
        _ => false,
    }
}

/// Checks a user password with Algorithms 4 and 5 (comparison of the U value).
fn user_matches(p: &Legacy, key: &[u8]) -> bool {
    // R2: U is the padding string encrypted with the file key
    if p.revision == 2.0 {
        return same(&rc4(key, &PAD), p.user, 32);
    }
    // R3/R4: MD5 of padding and ID, then 20 RC4 passes with the key XORed with 0..19; 16 bytes are compared
    let mut x = rc4(key, &md5(&[&PAD[..], p.first_id].concat()));
    for pass in 1..=19 {
        x = rc4(&xored(key, pass), &x);
    }
    same(&x, p.user, 16)
}

/// Authenticates for revisions 2–4: as the user password, then as the owner password. Returns the file key.
fn auth_r234(p: &Legacy, password: &str) -> Option<Vec<u8>> {
    // 1. As the user password
    let user = legacy_password(password);
    let key = file_key_r234(p, &user);
    if user_matches(p, &key) {
        return Some(key);
    }
    // 2. As the owner password (Algorithm 7): it decrypts /O into the padded user password
    let mut hash = md5(&user);
    if p.revision >= 3.0 {
        for _ in 0..50 {
            hash = md5(&hash);
        }
    }
    hash.truncate(p.length);
    let mut recovered: Vec<u8> = p.owner.iter().take(32).copied().collect();
    if p.revision == 2.0 {
        recovered = rc4(&hash, &recovered);
    } else {
        for pass in (0..=19).rev() {
            recovered = rc4(&xored(&hash, pass), &recovered);
        }
    }
    // What /O decrypted to is tried as the user password
    let key = file_key_r234(p, &recovered);
    user_matches(p, &key).then_some(key)
}

/// Rounds after which the R6 hash is given up (real files need under 100).
const MAX_HASH_ROUNDS: usize = 2048;

/// Algorithm 2.B (R6): the hardened hash; R5 uses a single SHA-256.
fn hash_r56(revision: f64, password: &[u8], salt: &[u8], udata: &[u8]) -> Result<Vec<u8>, EngineError> {
    let mut k = sha256(&[password, salt, udata].concat());
    if revision == 5.0 {
        return Ok(k);
    }
    // R6: at least 64 rounds of AES-128-CBC over 64 copies of (password, K, udata)
    let mut round = 0_usize;
    loop {
        let repeated = [password, &k, udata].concat().repeat(64);
        // K is at least 32 bytes: the first 16 are the key, the next 16 the vector
        let (Some(key), Some(iv)) = (k.get(..16), k.get(16..32)) else { break };
        let Some(aes) = Aes::new(key) else { break };
        let e = aes.cbc_encrypt(iv, &repeated);
        // 256 ≡ 1 (mod 3), so the 128-bit number mod 3 is the byte sum mod 3; it picks the next hash
        let sum: u32 = e.iter().take(16).map(|&b| u32::from(b)).sum();
        k = match sum % 3 {
            0 => sha256(&e),
            1 => sha384(&e),
            _ => sha512(&e),
        };
        round = round.saturating_add(1);
        // Stop after round 64 once the last byte of E is no more than (rounds − 32)
        if round >= 64 && usize::from(e.last().copied().unwrap_or(0)) <= round.saturating_sub(32) {
            break;
        }
        if round > MAX_HASH_ROUNDS {
            return Err(EngineError::CorruptDocument { reason: "password hash did not converge".into() });
        }
    }
    k.truncate(32);
    Ok(k)
}

/// Authenticates for revisions 5 and 6 (Algorithm 2.A): user then owner. Returns the file key.
fn auth_r56(
    revision: f64,
    password: &str,
    o: &[u8],
    u: &[u8],
    oe: &[u8],
    ue: &[u8],
) -> Result<Option<Vec<u8>>, EngineError> {
    // The password is UTF-8, at most 127 bytes; /U and /O are 48 bytes: hash, validation salt, key salt
    let password = password.as_bytes();
    let pw = password.get(..127).unwrap_or(password);
    let short = || EngineError::CorruptDocument { reason: "encryption entries too short".into() };
    let u48 = u.get(..48).ok_or_else(short)?;
    let o48 = o.get(..48).ok_or_else(short)?;
    // The wrapped key: the first 32 bytes of /UE or /OE under the hash, with a zero vector
    let unwrap = |key: Vec<u8>, wrapped: &[u8]| {
        Aes::new(&key).map(|aes| aes.cbc_decrypt(&[0; 16], wrapped.get(..32).unwrap_or(wrapped)))
    };
    // 1. User password: the hash of (password + validation salt) equals the first 32 bytes of /U
    // 2. Owner password: the same with /U appended to the hashed data, against /O and /OE
    for (stored, wrapped, udata) in [(u48, ue, &[][..]), (o48, oe, u48)] {
        let (Some(validation), Some(key_salt)) = (stored.get(32..40), stored.get(40..48)) else { return Err(short()) };
        if same(&hash_r56(revision, pw, validation, udata)?, stored, 32) {
            return Ok(unwrap(hash_r56(revision, pw, key_salt, udata)?, wrapped));
        }
    }
    Ok(None)
}
