//! Hashes, ciphers and the decryption of password-protected Office files (`$SRC` `crypto/*`). The primitives come
//! from RustCrypto; what is here is the key derivation of the file formats. Nothing encrypts user data: the one
//! encrypting call exists because the PDF password hash needs it.

pub mod legacy;
pub mod ooxml;

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
// RC4 is built on a newer `cipher` crate, with its own copies of these traits
use rc4::{KeyInit as Rc4KeyInit, Rc4, StreamCipher};
use sha1::{Digest, Sha1};

#[must_use]
pub fn md5(data: &[u8]) -> Vec<u8> {
    md5::Md5::digest(data).to_vec()
}

#[must_use]
pub fn sha1(data: &[u8]) -> Vec<u8> {
    Sha1::digest(data).to_vec()
}

#[must_use]
pub fn sha256(data: &[u8]) -> Vec<u8> {
    sha2::Sha256::digest(data).to_vec()
}

#[must_use]
pub fn sha384(data: &[u8]) -> Vec<u8> {
    sha2::Sha384::digest(data).to_vec()
}

#[must_use]
pub fn sha512(data: &[u8]) -> Vec<u8> {
    sha2::Sha512::digest(data).to_vec()
}

/// A hash function as the encryption descriptors name it.
pub type HashFn = fn(&[u8]) -> Vec<u8>;

/// The hash of an ECMA-376 algorithm name, such as `SHA512` or `sha-1`.
#[must_use]
pub fn hash_by_name(name: &str) -> Option<HashFn> {
    // Anything else is unsupported encryption
    // One hyphen is dropped, so both spellings are read
    match name.to_uppercase().replacen('-', "", 1).as_str() {
        "SHA1" => Some(sha1),
        "SHA256" => Some(sha256),
        "SHA384" => Some(sha384),
        "SHA512" => Some(sha512),
        _ => None,
    }
}

/// An AES key of 128, 192 or 256 bits. The block operations have no padding: a trailing partial block is dropped.
pub enum Aes {
    A128(aes::Aes128),
    A192(aes::Aes192),
    A256(aes::Aes256),
}

impl Aes {
    /// `None` unless the key is 16, 24 or 32 bytes.
    #[must_use]
    pub fn new(key: &[u8]) -> Option<Self> {
        // The length picks the variant
        match key.len() {
            16 => aes::Aes128::new_from_slice(key).ok().map(Self::A128),
            24 => aes::Aes192::new_from_slice(key).ok().map(Self::A192),
            32 => aes::Aes256::new_from_slice(key).ok().map(Self::A256),
            _ => None,
        }
    }

    fn block(&self, block: &mut [u8; 16], decrypt: bool) {
        // AES blocks are 16 bytes for every key
        // The same block operation for each key size
        let block = GenericArray::from_mut_slice(block);
        match (self, decrypt) {
            (Self::A128(c), true) => c.decrypt_block(block),
            (Self::A192(c), true) => c.decrypt_block(block),
            (Self::A256(c), true) => c.decrypt_block(block),
            (Self::A128(c), false) => c.encrypt_block(block),
            (Self::A192(c), false) => c.encrypt_block(block),
            (Self::A256(c), false) => c.encrypt_block(block),
        }
    }

    /// Each block on its own.
    #[must_use]
    pub fn ecb_decrypt(&self, data: &[u8]) -> Vec<u8> {
        // No chaining
        let mut out = Vec::with_capacity(data.len());
        // Whole blocks only
        for &block in data.as_chunks::<16>().0 {
            let mut block = block;
            self.block(&mut block, true);
            out.extend_from_slice(&block);
        }
        out
    }

    /// Cipher block chaining. An initialisation vector shorter than 16 bytes counts as zeros where it ends.
    #[must_use]
    pub fn cbc_decrypt(&self, iv: &[u8], data: &[u8]) -> Vec<u8> {
        // The ciphertext is kept before it is decrypted
        let mut previous = first_block(iv);
        let mut out = Vec::with_capacity(data.len());
        // Each plain block is XORed with the ciphertext before it, the vector for the first
        for &cipher in data.as_chunks::<16>().0 {
            let mut block = cipher;
            self.block(&mut block, true);
            out.extend(block.iter().zip(previous).map(|(b, p)| b ^ p));
            previous = cipher;
        }
        out
    }

    /// Only the PDF R6 password hash encrypts.
    #[must_use]
    pub fn cbc_encrypt(&self, iv: &[u8], data: &[u8]) -> Vec<u8> {
        // The result chains into the next block
        let mut previous = first_block(iv);
        let mut out = Vec::with_capacity(data.len());
        // Each block is XORed with the previous ciphertext, then encrypted
        for &plain in data.as_chunks::<16>().0 {
            let mut block = plain;
            block.iter_mut().zip(previous).for_each(|(b, p)| *b ^= p);
            self.block(&mut block, false);
            out.extend_from_slice(&block);
            previous = block;
        }
        out
    }
}

/// The first 16 bytes, zeros where the input ends.
fn first_block(bytes: &[u8]) -> [u8; 16] {
    let mut block = [0; 16];
    block.iter_mut().zip(bytes).for_each(|(to, &from)| *to = from);
    block
}

/// XORs the RC4 keystream of `key` into `data`; an empty or over-long key leaves it as it is.
pub fn rc4_apply(key: &[u8], data: &mut [u8]) {
    // Every caller derives a key of 5 to 16 bytes
    if let Ok(mut cipher) = <Rc4 as Rc4KeyInit>::new_from_slice(key) {
        cipher.apply_keystream(data);
    }
}

/// Whether two byte strings are equal, without stopping at the first difference.
pub(crate) fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

/// A password as UTF-16LE bytes, the form every Office key derivation hashes.
pub(crate) fn utf16le(password: &str) -> Vec<u8> {
    password.encode_utf16().flat_map(u16::to_le_bytes).collect()
}
