//! P1-02: the XML parser and the containers against what `$SRC` reads (`data/*.jsonl`, made by `data/generate-*.ts`).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vd_contracts::{EngineError, OpenLimits};
use vd_engine_base::package::cfb::CompoundFile;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::package::xml::{Child, XNode, XmlLimits, parse_xml, parse_xml_streamed};
use vd_formats::{LimitsProfile, limits_for};

fn data(name: &str) -> PathBuf {
    // Fixtures sit beside the tests
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

/// The tree as the generator writes it.
fn tree(node: &XNode) -> Value {
    // Same fields as the generator: name, attributes in order, children
    // Text children stay strings
    let children: Vec<Value> = node
        .children
        .iter()
        .map(|child| match child {
            Child::Text(text) => json!(text),
            Child::Element(element) => tree(element),
        })
        .collect();
    let attrs: Vec<Value> = node.attrs.iter().map(|(k, v)| json!([k, v])).collect();
    json!({ "n": node.name, "a": attrs, "c": children })
}

/// The tree as `JSON.stringify` of the generator writes it: the keys keep their order, which a `Value` does not.
fn tree_text(node: &XNode) -> String {
    // Children first, joined as an array would be
    // Strings are escaped by `serde_json`, as `JSON.stringify` does
    let children: Vec<String> = node
        .children
        .iter()
        .map(|child| match child {
            Child::Text(text) => json!(text).to_string(),
            Child::Element(element) => tree_text(element),
        })
        .collect();
    let attrs: Vec<Value> = node.attrs.iter().map(|(k, v)| json!([k, v])).collect();
    let (name, attrs, children) = (json!(node.name), Value::Array(attrs), children.join(","));
    format!("{{\"n\":{name},\"a\":{attrs},\"c\":[{children}]}}")
}

/// The `$SRC` class of an error with its message, as `message` of the class builds it.
fn failure(error: &EngineError) -> Value {
    json!({ "e": error.class_name(), "m": error.to_string() })
}

/// Only the error class and the reason must match; the two languages prefix messages differently.
fn same_outcome(expected: &Value, actual: &Value) -> bool {
    let Some(class) = expected.get("e") else { return expected == actual };
    let reason = |v: &Value| v["m"].as_str().unwrap_or("").rsplit(": ").next().unwrap_or("").to_owned();
    actual.get("e") == Some(class) && reason(expected) == reason(actual)
}

/// Runs the XML cases of one file; returns how many there were and the first differences.
fn xml_cases(path: &Path) -> (usize, Vec<String>) {
    // One case per line: the document, its limits and both outcomes
    // Only the first few differences are kept for the message
    let text = std::fs::read_to_string(path).unwrap();
    let mut differences = Vec::new();
    let mut count = 0;
    for line in text.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        count += 1;
        let doc = case["doc"].as_str().unwrap();
        let limits = XmlLimits {
            max_depth: u32::try_from(case["depth"].as_u64().unwrap()).unwrap(),
            max_nodes: case["nodes"].as_u64().unwrap(),
        };
        // 1. The whole tree
        let plain = match parse_xml(doc, limits) {
            Ok(root) => json!({ "t": tree(&root) }),
            Err(error) => failure(&error),
        };
        // 2. With the hook of the `$SRC` test: rows, cells at depth 2 and texts are taken
        let mut handed = Vec::new();
        let mut hook = |node: XNode, depth: usize, _: &str| {
            if node.name == "row" || (node.name == "c" && depth == 2) || node.name == "t" {
                handed.push(tree(&node));
                return None;
            }
            Some(node)
        };
        let hooked = match parse_xml_streamed(doc, limits, &mut hook) {
            Ok(root) => json!({ "t": tree(&root), "h": handed }),
            Err(error) => failure(&error),
        };
        if !same_outcome(&case["plain"], &plain) || !same_outcome(&case["hooked"], &hooked) {
            differences.push(format!("{doc:?}\n  want {}\n  got  {plain}", case["plain"]));
        }
    }
    differences.truncate(5);
    (count, differences)
}

// v1.0: [F-PERF-04]
#[test]
fn package_xml_reads_like_src_on_random_and_real_parts() {
    // 3 real-looking parts, then 250 of each of the four random families
    let (count, differences) = xml_cases(&data("xml-cases.jsonl"));
    assert_eq!(count, 1003);
    assert!(differences.is_empty(), "{differences:#?}");
}

/// The full 32,003 cases: `VD_XML_CASES=<file> cargo nextest run -p vd-engine-base --run-ignored all`.
#[test]
#[ignore = "needs a generated file"]
fn package_xml_full_parity() {
    // The path comes from whoever generated the file
    let path = std::env::var("VD_XML_CASES").unwrap();
    let (count, differences) = xml_cases(Path::new(&path));
    println!("xml parity: {count} cases, {} differences shown", differences.len());
    assert!(differences.is_empty(), "{differences:#?}");
}

fn short_sha(bytes: &[u8]) -> String {
    // The first 8 bytes of SHA-256, in hex
    Sha256::digest(bytes).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// An error as the container generator names it.
fn named(error: &EngineError) -> String {
    // A limit also says which one
    match error {
        EngineError::Limit { limit, .. } => format!("{}:{limit}", error.class_name()),
        _ => error.class_name().to_owned(),
    }
}

fn zip_outcome(bytes: Vec<u8>, limits: OpenLimits) -> Value {
    // Same order of calls as the generator: media bytes are cached
    // Per part: its bytes
    // then its tree, for XML parts
    // then its relationships
    // A failure is recorded by name in the place of the value
    let mut package = match OpcPackage::open(bytes, limits) {
        Ok(package) => package,
        Err(error) => return json!({ "open": named(&error) }),
    };
    let names: Vec<String> = package.names().map(str::to_owned).collect();
    let mut parts = Vec::new();
    for name in names {
        let lower = name.to_lowercase();
        let content = match package.bytes(&name) {
            Ok(Some(b)) => format!("{}:{}", b.len(), short_sha(&b)),
            Ok(None) => "none".into(),
            Err(error) => named(&error),
        };
        let mut row = vec![json!(name), json!(content)];
        if lower.ends_with(".xml") || lower.ends_with(".rels") {
            row.push(json!(match package.xml(&name) {
                Ok(Some(x)) => short_sha(tree_text(&x).as_bytes()),
                Ok(None) => "none".into(),
                Err(error) => named(&error),
            }));
        }
        if !lower.ends_with(".rels") {
            row.push(json!(match package.rels(&name) {
                Ok(rels) => {
                    let rows: Vec<Value> = rels.iter().map(|r| json!([r.id, r.kind, r.target, r.external])).collect();
                    short_sha(Value::Array(rows).to_string().as_bytes())
                }
                Err(error) => named(&error),
            }));
        }
        parts.push(Value::Array(row));
    }
    json!({ "open": "ok", "parts": parts })
}

fn cfb_outcome(bytes: Vec<u8>, limits: OpenLimits) -> Value {
    // Open, then every stream by name
    // Errors are recorded in place of the value
    let file = match CompoundFile::parse(bytes, limits.max_part_bytes) {
        Ok(file) => file,
        Err(error) => return json!({ "open": named(&error) }),
    };
    let row = |name: &str| {
        let content = match file.stream(name) {
            Ok(Some(b)) => format!("{}:{}", b.len(), short_sha(&b)),
            Ok(None) => "none".into(),
            Err(error) => named(&error),
        };
        json!([name, content])
    };
    json!({ "open": "ok", "parts": file.names().map(row).collect::<Vec<_>>() })
}

/// The bytes of one case: the corpus file, cut or with bytes changed as the line says.
fn case_bytes(case: &Value) -> Vec<u8> {
    // First the cut, then the changed bytes
    // Both are written in the line, so both languages build the same input
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/corpus");
    let mut bytes = std::fs::read(corpus.join(case["file"].as_str().unwrap())).unwrap();
    if let Some(cut) = case["cut"].as_u64() {
        bytes.truncate(usize::try_from(cut).unwrap());
    }
    for flip in case["flips"].as_array().into_iter().flatten() {
        let at = usize::try_from(flip[0].as_u64().unwrap()).unwrap();
        bytes[at] ^= u8::try_from(flip[1].as_u64().unwrap()).unwrap();
    }
    bytes
}

fn case_limits(case: &Value) -> OpenLimits {
    // Desktop limits, with the few values the line tightens
    // Absent values keep the default
    let mut limits = limits_for(LimitsProfile::Desktop);
    let set = &case["limits"];
    if let Some(v) = set["maxZipEntries"].as_u64() {
        limits.max_zip_entries = u32::try_from(v).unwrap();
    }
    limits.max_part_bytes = set["maxPartBytes"].as_u64().unwrap_or(limits.max_part_bytes);
    limits.max_total_bytes = set["maxTotalBytes"].as_u64().unwrap_or(limits.max_total_bytes);
    if let Some(v) = set["maxXmlDepth"].as_u64() {
        limits.max_xml_depth = u32::try_from(v).unwrap();
    }
    limits.max_xml_nodes = set["maxXmlNodes"].as_u64().unwrap_or(limits.max_xml_nodes);
    limits.max_compression_ratio = set["maxCompressionRatio"].as_f64().unwrap_or(limits.max_compression_ratio);
    limits
}

#[test]
fn package_containers_of_the_corpus_read_like_src() {
    // Every line is one file (or damaged copy) with what `$SRC` read
    // Open errors must match exactly
    // Then every part, row by row
    // Differences are collected, not stopped at, so one run shows their kind
    let text = std::fs::read_to_string(data("containers.jsonl")).unwrap();
    let mut differences = Vec::new();
    let mut stricter = Vec::new();
    let mut count = 0;
    for line in text.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        count += 1;
        let (bytes, limits) = (case_bytes(&case), case_limits(&case));
        let got = if case["kind"] == "zip" { zip_outcome(bytes, limits) } else { cfb_outcome(bytes, limits) };
        let label =
            || format!("{} cut={} flips={} limits={}", case["file"], case["cut"], case["flips"], case["limits"]);
        if got["open"] != case["open"] {
            differences.push(format!("{}: open {} got {}", label(), case["open"], got["open"]));
            continue;
        }
        let (want, have) = (case["parts"].as_array(), got["parts"].as_array());
        if want.map(Vec::len) != have.map(Vec::len) {
            differences.push(format!("{}: part count", label()));
        }
        for (w, h) in want.into_iter().flatten().zip(have.into_iter().flatten()) {
            if w == h {
                continue;
            }
            // Allowed on damaged bytes only: v2 reports damage where `fflate` handed out partial or zero bytes
            let damaged = case["flips"].is_array() || case["cut"].is_u64();
            if damaged && h[1] == "CorruptDocumentError" && w[0] == h[0] {
                stricter.push(format!("{}\t{}", count, w[0].as_str().unwrap_or("")));
            } else {
                differences.push(format!("{}: want {w} got {h}", label()));
            }
        }
    }
    if let Ok(out) = std::env::var("VD_STRICT_OUT") {
        std::fs::write(out, stricter.join("\n")).unwrap();
    }
    println!("containers: {count} cases, {} stricter parts, {} differences", stricter.len(), differences.len());
    let shown: Vec<&String> = differences.iter().take(10).collect();
    if let Ok(out) = std::env::var("VD_DIFF_OUT") {
        std::fs::write(out, differences.join("\n")).unwrap();
    }
    assert_eq!(count, 1373);
    assert!(differences.is_empty(), "{shown:#?}");
}
