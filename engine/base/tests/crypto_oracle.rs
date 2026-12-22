//! P1-03: hashes, ciphers and Office decryption against Node's crypto and `$SRC` (`data/crypto.jsonl`, made by
//! `data/generate-crypto.ts`), with the v1.0 tests (`crypto.test.ts` 1, 2 and `legacy.test.ts` 1).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

mod common;

use std::collections::HashMap;
use std::path::Path;

use common::{field_bytes, load};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vd_contracts::EngineError;
use vd_engine_base::crypto::legacy::{self, LegacyCipher};
use vd_engine_base::crypto::ooxml::decrypt_ooxml;
use vd_engine_base::crypto::{Aes, md5, sha1, sha256, sha384, sha512};
use vd_engine_base::package::cfb::CompoundFile;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn short_sha(bytes: &[u8]) -> String {
    // The first 16 hex digits, as the generator writes them
    hex(Sha256::digest(bytes).get(..8).unwrap())
}

fn failed(error: &EngineError) -> Value {
    // The `$SRC` class name, which is what the generator records
    json!({ "error": error.class_name() })
}

fn of_kind(kind: &str) -> Vec<Value> {
    let found: Vec<Value> = load("crypto.jsonl").into_iter().filter(|c| c["kind"] == kind).collect();
    assert!(!found.is_empty(), "no {kind} cases");
    found
}

fn text<'a>(case: &'a Value, field: &str) -> &'a str {
    case[field].as_str().unwrap()
}

fn corpus(file: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/corpus").join(file)).unwrap()
}

fn compound(bytes: &[u8]) -> CompoundFile {
    CompoundFile::parse(bytes.to_vec(), 1 << 30).unwrap()
}

#[test]
fn crypto_hashes_match_node() {
    // Five hashes for each input, in one order
    // `crypto.test.ts` 1 and `legacy.test.ts` 1: every hash at the padding boundaries, and the RFC 1321 strings
    let cases = of_kind("hash");
    for case in &cases {
        let data = field_bytes(case, "data");
        let got = [md5, sha1, sha256, sha384, sha512].map(|h| hex(&h(&data)));
        assert_eq!(json!(got), case["out"], "length {}", data.len());
    }
    assert_eq!(cases.len(), 15);
    assert_eq!(hex(&md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
}

#[test]
fn crypto_aes_reverses_what_node_encrypts() {
    // `crypto.test.ts` 2: CBC and ECB at 128, 192 and 256 bits
    for case in of_kind("aes") {
        let aes = Aes::new(&field_bytes(&case, "key")).unwrap();
        let (iv, plain) = (field_bytes(&case, "iv"), field_bytes(&case, "plain"));
        assert_eq!(aes.cbc_decrypt(&iv, &field_bytes(&case, "cbc")), plain);
        assert_eq!(aes.ecb_decrypt(&field_bytes(&case, "ecb")), plain);
        // The one encrypting call, which the PDF password hash uses
        assert_eq!(aes.cbc_encrypt(&iv, &plain), field_bytes(&case, "cbc"));
    }
    assert!(Aes::new(&[0; 15]).is_none());
}

/// The compound file of an `ooxml` case: a corpus file, or a base file with replacements.
fn package_of(case: &Value, bases: &HashMap<String, Vec<u8>>) -> Vec<u8> {
    // A corpus case names its file
    if let Some(file) = case["file"].as_str() {
        return corpus(file);
    }
    let mut bytes = bases[text(case, "base")].clone();
    // Each replacement overwrites as many bytes as it has
    for patch in case["patch"].as_array().unwrap() {
        let at = usize::try_from(patch[0].as_u64().unwrap()).unwrap();
        let new = field_bytes(&json!({ "b": patch[1] }), "b");
        bytes[at..at + new.len()].copy_from_slice(&new);
    }
    bytes
}

fn bases() -> HashMap<String, Vec<u8>> {
    of_kind("base").iter().map(|c| (text(c, "name").to_owned(), field_bytes(c, "bytes"))).collect()
}

/// Why the port may answer differently: each is a damaged descriptor that `$SRC` lets through or fails untyped.
fn deliberate(got: &Value, want: &Value) -> Option<&'static str> {
    match () {
        // A key size AES does not have: a plain `Error` there
        () if want["error"] == "Error" && got["error"] == "UnsupportedFormatError" => Some("untyped key size error"),
        // A hash size that compares nothing accepts every password there
        () if want.get("error").is_none() && got["error"] == "CorruptDocumentError" => Some("empty hash comparison"),
        () => None,
    }
}

#[test]
fn crypto_packages_open_or_fail_as_v1() {
    // Each case ends as a package hash or an error class
    // A difference must have a named reason
    let bases = bases();
    let mut differences = Vec::new();
    let mut excused = Vec::new();
    let cases = of_kind("ooxml");
    for case in &cases {
        let bytes = package_of(case, &bases);
        let max = case["max"].as_u64().unwrap();
        // A damaged compound file fails to parse with the same kind of error
        let got = CompoundFile::parse(bytes, max.max(1 << 20))
            .and_then(|cf| decrypt_ooxml(&cf, case["password"].as_str(), max))
            .map_or_else(|e| failed(&e), |p| json!({ "size": p.len(), "sha": short_sha(&p) }));
        if got != case["out"] {
            let name = format!("{}: port {got} v1.0 {}", text(case, "name"), case["out"]);
            match deliberate(&got, &case["out"]) {
                Some(reason) => excused.push(format!("{reason}: {name}")),
                None => differences.push(name),
            }
        }
    }
    println!("crypto: {} packages, deliberate: {excused:#?}", cases.len());
    assert!(differences.is_empty(), "{differences:#?}");
    assert!(cases.len() >= 200);
}

fn open(case: &Value) -> Result<LegacyCipher, EngineError> {
    let at = usize::try_from(case["at"].as_u64().unwrap()).unwrap();
    legacy::open_rc4(&field_bytes(case, "header"), at, text(case, "password"))
}

#[test]
fn crypto_rc4_headers_open_or_fail_as_v1() {
    // A failure is compared by class
    // A success by where the header ends and by keystream
    let cases = of_kind("rc4");
    for case in &cases {
        // The block keys show the derivation: blocks 0, 1 and 513 of a known zero stream
        let got = match open(case) {
            Err(e) => failed(&e),
            Ok(cipher) => {
                let LegacyCipher::Rc4 { header_end, .. } = cipher else { unreachable!() };
                let mut stream = vec![0; 514 * 16];
                legacy::decrypt_ranges(&mut stream, &cipher, 16, &[(0, 514 * 16)]);
                let blocks = [0usize, 1, 513].map(|b| hex(&stream[b * 16..b * 16 + 16]));
                json!({ "end": header_end, "blocks": blocks })
            }
        };
        // Recorded keys are turned into the same keystream
        let want = match case["out"].get("keys") {
            None => case["out"].clone(),
            Some(keys) => {
                // The keystream each recorded key gives
                let blocks: Vec<String> = keys
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|k| {
                        let key: Vec<u8> = (0..k.as_str().unwrap().len() / 2)
                            .map(|i| u8::from_str_radix(&k.as_str().unwrap()[i * 2..i * 2 + 2], 16).unwrap())
                            .collect();
                        let mut stream = vec![0; 16];
                        vd_engine_base::crypto::rc4_apply(&key, &mut stream);
                        hex(&stream)
                    })
                    .collect();
                json!({ "end": case["out"]["end"], "blocks": blocks })
            }
        };
        assert_eq!(got, want, "{}", text(case, "name"));
    }
    assert!(cases.len() >= 400);
}

#[test]
fn crypto_xor_verifier_and_array_match_v1() {
    for case in of_kind("xor") {
        let (password, latin) = (text(&case, "password"), field_bytes(&case, "latin"));
        let verifier = u32::try_from(case["verifier"].as_u64().unwrap()).unwrap();
        if !latin.is_empty() {
            assert_eq!(legacy::xor_verifier(&latin), verifier, "{password}");
        }
        assert_eq!(hex(&legacy::xor_array(&latin)), text(&case, "array"), "{password}");
        // The right password gives the array, another verifier is refused
        let got = match legacy::open_xor(verifier, password) {
            Ok(LegacyCipher::Xor(array)) => json!(hex(&array)),
            // Makes the assertion below fail with the unexpected cipher in the message
            Ok(other) => json!(format!("{other:?}")),
            Err(e) => failed(&e),
        };
        assert_eq!(got, case["out"], "{password}");
        assert!(matches!(legacy::open_xor(verifier ^ 1, password), Err(EngineError::WrongPassword)), "{password}");
    }
}

#[test]
fn crypto_range_decryption_matches_v1() {
    // Overlapping and out-of-range ranges included
    for (n, case) in of_kind("ranges").iter().enumerate() {
        // No header means XOR obfuscation with the password "pw"
        let cipher = match case["header"].as_str() {
            Some(_) => legacy::open_rc4(&field_bytes(case, "header"), 0, "pw").unwrap(),
            None => legacy::open_xor(legacy::xor_verifier(b"pw"), "pw").unwrap(),
        };
        let ranges: Vec<(usize, usize)> = serde_json::from_value(case["ranges"].clone()).unwrap();
        let mut data = field_bytes(case, "data");
        let block = usize::try_from(case["block"].as_u64().unwrap()).unwrap();
        legacy::decrypt_ranges(&mut data, &cipher, block, &ranges);
        assert_eq!(short_sha(&data), text(case, "out"), "case {n}");
    }
}

#[test]
fn crypto_corpus_doc_files_decrypt_to_the_same_streams() {
    // Real files of the frozen corpus, right and wrong passwords
    // The Table stream is picked by a flag
    // The first 68 bytes of the document stream stay plain
    // Both streams are compared by hash
    let cases = of_kind("doc");
    for case in &cases {
        let cf = compound(&corpus(text(case, "file")));
        let mut word = cf.stream("WordDocument").unwrap().unwrap();
        let flags = u16::from_le_bytes([word[10], word[11]]);
        let mut table = cf.stream(if flags & 0x200 != 0 { "1Table" } else { "0Table" }).unwrap().unwrap();
        let password = text(case, "password");
        // As the `.doc` reader will use it: XOR takes its verifier from the file header
        let cipher = if flags & 0x8000 != 0 {
            legacy::open_xor(u32::from_le_bytes(word[14..18].try_into().unwrap()), password)
        } else {
            legacy::open_rc4(&table, 0, password)
        };
        let got = cipher.map_or_else(
            |e| failed(&e),
            |cipher| {
                let start = match cipher {
                    LegacyCipher::Rc4 { header_end, .. } => header_end,
                    LegacyCipher::Xor(_) => 0,
                };
                let (word_len, table_len) = (word.len(), table.len());
                legacy::decrypt_ranges(&mut word, &cipher, 512, &[(68, word_len)]);
                legacy::decrypt_ranges(&mut table, &cipher, 512, &[(start, table_len)]);
                json!([short_sha(&word), short_sha(&table)])
            },
        );
        assert_eq!(got, case["out"], "{} {password}", text(case, "file"));
    }
    assert!(cases.len() >= 8);
}

#[test]
fn crypto_wrong_empty_and_missing_passwords_are_typed() {
    // An empty password is an attempt, a missing one is a question
    let cf = compound(&bases()["agile ascii"]);
    for (password, want) in
        [(Some("s3cre"), "WrongPasswordError"), (Some(""), "WrongPasswordError"), (None, "NeedsPasswordError")]
    {
        assert_eq!(decrypt_ooxml(&cf, password, 1 << 30).unwrap_err().class_name(), want, "{password:?}");
    }
    // The right password still opens the same file
    assert_eq!(decrypt_ooxml(&cf, Some("s3cret"), 1 << 30).unwrap().len(), 9000);
}

#[test]
// The deadline needs `expect` to say what went wrong
#[allow(clippy::expect_used)]
fn crypto_unknown_algorithm_and_huge_spin_count_are_refused() {
    let bytes = bases()["agile ascii"].clone();
    let replace = |from: &str, to: &str| {
        let at = bytes.windows(from.len()).position(|w| w == from.as_bytes()).unwrap();
        let mut out = bytes.clone();
        out[at..at + to.len()].copy_from_slice(to.as_bytes());
        compound(&out)
    };
    // An algorithm name outside the four
    let unknown = replace("hashAlgorithm=\"SHA512\"", "hashAlgorithm=\"MD5\"   ");
    assert_eq!(decrypt_ooxml(&unknown, Some("s3cret"), 1 << 30).unwrap_err().class_name(), "UnsupportedFormatError");
    // A count over ten million is refused before any hashing
    let spin = replace("spinCount=\"500\"", "spinCount=\"1e8\"");
    // With a deadline: without the limit this would hash a hundred million times rather than fail
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(decrypt_ooxml(&spin, Some("s3cret"), 1 << 30)));
    let error =
        wait.recv_timeout(std::time::Duration::from_secs(20)).expect("the spin limit was not applied").unwrap_err();
    assert_eq!(
        error,
        EngineError::Limit { limit: "spinCount".to_owned(), value: Some(100_000_000), max: Some(10_000_000) }
    );
}

#[test]
fn crypto_corpus_package_decrypts_to_a_zip_that_v1_read() {
    // The first corpus file that v1.0 opened
    // One frozen encrypted document: the inner bytes are those `$SRC` produced, and they are a ZIP
    let case = of_kind("ooxml")
        .into_iter()
        .find(|c| c["name"].as_str().unwrap().starts_with("corpus ") && c["out"]["sha"].is_string())
        .unwrap();
    let cf = compound(&corpus(text(&case, "file")));
    let plain = decrypt_ooxml(&cf, case["password"].as_str(), 1 << 30).unwrap();
    assert_eq!(json!({ "size": plain.len(), "sha": short_sha(&plain) }), case["out"]);
    assert!(plain.starts_with(b"PK\x03\x04"));
}
